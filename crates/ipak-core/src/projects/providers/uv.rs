//! uv owns project metadata, lock resolution and environment synchronization.
use super::super::*;
pub(in crate::projects) fn executable() -> Option<PathBuf> {
    let name = if cfg!(windows) { "uv.exe" } else { "uv" };
    crate::managers::runtime::resolve(name).or_else(|| {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?;
        [".local/bin", ".cargo/bin"]
            .into_iter()
            .map(|d| PathBuf::from(&home).join(d).join(name))
            .find(|p| p.is_file())
    })
}
fn metadata(root: &Path) -> Result<Option<toml::Value>, String> {
    let p = root.join("pyproject.toml");
    if !p.exists() {
        return Ok(None);
    }
    let p = confined_file(root, &p)?;
    let bytes = std::fs::read(&p).map_err(|_| "Could not read project settings.")?;
    if bytes.len() > 1024 * 1024 {
        return Err("Project settings are too large.".into());
    }
    let value = std::str::from_utf8(&bytes).map_err(|_| "Project settings must be UTF-8.")?;
    toml::from_str(value)
        .map(Some)
        .map_err(|_| "Repair pyproject.toml before managing this environment.".into())
}
pub(in crate::projects) fn issue(root: &Path) -> Result<Option<String>, String> {
    let data = metadata(root)?;
    if root.join("poetry.lock").exists()
        || root.join("Pipfile").exists()
        || data
            .as_ref()
            .and_then(|d| d.get("tool"))
            .and_then(|d| d.get("poetry"))
            .is_some()
    {
        return Ok(Some("This project uses another environment manager. Its dependencies are read-only in iPak.".into()));
    }
    if data
        .as_ref()
        .and_then(|d| d.get("tool"))
        .and_then(|d| d.get("uv"))
        .is_some_and(|uv| {
            uv.get("workspace").is_some()
                || uv.get("managed").and_then(|v| v.as_bool()) == Some(false)
        })
    {
        return Ok(Some(
            "This uv workspace or unmanaged project is not supported yet.".into(),
        ));
    }
    Ok(None)
}
pub(in crate::projects) fn detect(
    root: &Path,
    has_environment: bool,
) -> Result<Option<String>, String> {
    let data = metadata(root)?;
    if issue(root)?.is_some() {
        return Ok(Some("uv".into()));
    }
    if root.join("uv.lock").exists()
        || std::fs::read_to_string(root.join(".venv/pyvenv.cfg")).is_ok_and(|cfg| {
            cfg.lines()
                .any(|line| line.trim_start().starts_with("uv ="))
        })
        || data.as_ref().is_some_and(|v| {
            v.get("project").is_some() || v.get("tool").and_then(|t| t.get("uv")).is_some()
        })
    {
        return Ok(Some("uv".into()));
    }
    Ok(has_environment.then(|| "venv".into()))
}
pub(in crate::projects) fn direct_packages(root: &Path) -> Result<Vec<String>, String> {
    let data = metadata(root)?;
    Ok(data
        .as_ref()
        .and_then(|v| v.get("project"))
        .and_then(|v| v.get("dependencies"))
        .and_then(|v| v.as_array())
        .map(|deps| {
            deps.iter()
                .filter_map(|v| v.as_str())
                .map(|v| {
                    v.trim()
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c))
                        .collect::<String>()
                        .to_ascii_lowercase()
                        .replace(['_', '.'], "-")
                })
                .collect()
        })
        .unwrap_or_default())
}
fn validate_files(root: &Path) -> Result<(), String> {
    for name in ["pyproject.toml", "uv.lock", "uv.toml", ".python-version"] {
        let path = root.join(name);
        if path.symlink_metadata().is_ok() {
            confined_file(root, &path)?;
        }
    }
    // Do not accidentally enlist a selected folder into a parent workspace.
    for ancestor in root.ancestors().skip(1) {
        if let Ok(Some(value)) = metadata(ancestor) {
            if value
                .get("tool")
                .and_then(|t| t.get("uv"))
                .and_then(|u| u.get("workspace"))
                .is_some()
            {
                return Err(
                    "Select a standalone project. uv workspaces are not supported yet.".into(),
                );
            }
        }
    }
    Ok(())
}
pub(in crate::projects) fn commands(
    root: &Path,
    dir: Option<&Path>,
    change: &Change,
) -> Result<Vec<Vec<String>>, String> {
    validate_files(root)?;
    if let Some(issue) = issue(root)? {
        return Err(issue);
    }
    if dir.is_some_and(|d| d.file_name().is_some_and(|n| n != ".venv")) {
        return Err("uv projects must use .venv in the selected folder.".into());
    }
    let mut steps = vec![];
    let folder = root.file_name().unwrap_or_default().to_string_lossy();
    let project_name = folder
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let project_name = if project_name.is_empty() {
        "python-project"
    } else {
        &project_name
    };
    if ["create", "sync", "install", "requirements"].contains(&change.action.as_str())
        && !root.join("pyproject.toml").exists()
    {
        steps.push(vec![
            "init".into(),
            "--bare".into(),
            "--no-workspace".into(),
            "--no-pin-python".into(),
            "--vcs".into(),
            "none".into(),
            "--name".into(),
            project_name.into(),
        ]);
    }
    let args: Vec<String> = match change.action.as_str() {
        "create" | "sync" => vec!["sync".into()],
        "install" | "remove" | "update" => {
            let name = change.package.as_deref().ok_or("Enter a package name.")?;
            validate_name(name)?;
            match change.action.as_str() {
                "remove" => vec!["remove".into(), name.into()],
                "update" => vec!["sync".into(), "--upgrade-package".into(), name.into()],
                _ => vec!["add".into(), name.into()],
            }
        }
        "removeMany" => {
            let mut args = vec!["remove".into()];
            args.extend(removal_names(change.packages.clone())?);
            args
        }
        "requirements" => {
            let selected = change
                .requirements
                .as_ref()
                .ok_or("Choose a requirements file.")?;
            if !requirements(root).contains(selected) {
                return Err("Choose a detected requirements file.".into());
            }
            let path = confined_file(root, &root.join(selected))?;
            vec![
                "add".into(),
                "-r".into(),
                path.to_string_lossy().into_owned(),
            ]
        }
        _ => return Err("Unknown environment action.".into()),
    };
    if steps.is_empty() && !root.join("pyproject.toml").is_file() {
        return Err("Initialize this uv project first.".into());
    }
    if ["remove", "removeMany"].contains(&change.action.as_str()) {
        let direct = direct_packages(root)?;
        for name in args.iter().skip(1) {
            if !direct.contains(&name.to_ascii_lowercase().replace(['_', '.'], "-")) {
                return Err(
                    "Remove the direct dependency that requires this package instead.".into(),
                );
            }
        }
    }
    let mut args = args;
    if dir.is_none() {
        if let Some(python) = &change.python {
            for step in &mut steps {
                step.extend(["--python".into(), python.to_string_lossy().into_owned()]);
            }
            args.extend(["--python".into(), python.to_string_lossy().into_owned()]);
        }
    }
    steps.push(args);
    Ok(steps
        .into_iter()
        .map(|mut args| {
            let mut prefix = vec![
                "--no-progress".into(),
                "--directory".into(),
                root.to_string_lossy().into_owned(),
            ];
            prefix.append(&mut args);
            prefix
        })
        .collect())
}
pub(in crate::projects) fn start(
    engine: &Engine,
    root: &Path,
    dir: Option<&Path>,
    change: Change,
) -> Result<u64, String> {
    let executable = executable().ok_or("Install uv to manage this project.")?;
    let commands = commands(root, dir, &change)?;
    let action = match change.action.as_str() {
        "remove" | "removeMany" => Action::Remove,
        "update" | "sync" => Action::Update,
        _ => Action::Install,
    };
    engine.launch_project_sequence(
        Request {
            manager: "uv".into(),
            package: change
                .package
                .unwrap_or_else(|| "Python environment".into()),
            action,
        },
        executable,
        commands,
        root.into(),
        false,
    )
}
pub(in crate::projects) async fn inventory(
    python: &Path,
    outdated: bool,
) -> Result<Vec<Package>, String> {
    let uv = executable().ok_or("Install uv to read this environment.")?;
    let mut args = vec![
        "pip".into(),
        "list".into(),
        "--python".into(),
        python.to_string_lossy().into_owned(),
        "--format=json".into(),
    ];
    if outdated {
        args.push("--outdated".into());
    }
    let output = &crate::managers::runtime::NATIVE;
    use crate::managers::runtime::{ReadCommand, ReadOutput, ReadRunner};
    let result = output.read(&ReadCommand::new(uv, args)).await?;
    match result {
        ReadOutput::Text(text) => {
            serde_json::from_str(&text).map_err(|_| "Could not read uv packages.".into())
        }
        _ => Err("Could not read uv packages.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn change(action: &str, name: Option<&str>) -> Change {
        Change {
            project: "project-1".into(),
            action: action.into(),
            package: name.map(String::from),
            requirements: None,
            packages: vec![],
            manager: Some("uv".into()),
            python: None,
        }
    }
    fn project(root: &Path) {
        std::fs::write(
            root.join("pyproject.toml"),
            "[project]\nname='fixture'\nversion='0.1.0'\ndependencies=['typing_extensions>=4']\n",
        )
        .unwrap();
    }
    #[test]
    fn detects_project_metadata_and_preserves_unknown_managers() {
        let t = tempfile::tempdir().unwrap();
        assert!(super::super::detect(t.path(), false).unwrap().is_none());
        assert_eq!(
            super::super::detect(t.path(), true).unwrap().as_deref(),
            Some("venv")
        );
        project(t.path());
        assert_eq!(
            super::super::detect(t.path(), true).unwrap().as_deref(),
            Some("uv")
        );
        std::fs::write(t.path().join("poetry.lock"), "").unwrap();
        assert!(issue(t.path()).unwrap().is_some());
        assert!(commands(t.path(), None, &change("install", Some("requests"))).is_err());
    }
    #[test]
    fn mutations_use_project_commands_and_reject_indirect_removal() {
        let t = tempfile::tempdir().unwrap();
        project(t.path());
        let install = commands(t.path(), None, &change("install", Some("requests"))).unwrap();
        assert_eq!(&install[0][3..], &["add", "requests"]);
        assert!(!install[0].contains(&"pip".into()));
        let update = commands(t.path(), None, &change("update", Some("requests"))).unwrap();
        assert_eq!(&update[0][3..], &["sync", "--upgrade-package", "requests"]);
        assert!(commands(t.path(), None, &change("remove", Some("transitive"))).is_err());
        assert!(commands(t.path(), None, &change("remove", Some("typing-extensions"))).is_ok());
        assert!(commands(t.path(), None, &change("install", Some("--system"))).is_err());
    }
    #[test]
    fn new_uv_project_initializes_before_sync_and_workspaces_stay_untouched() {
        let t = tempfile::tempdir().unwrap();
        let plan = commands(t.path(), None, &change("create", None)).unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0][3], "init");
        assert_eq!(plan[1][3], "sync");
        assert!(!t.path().join("pyproject.toml").exists());
        std::fs::write(
            t.path().join("pyproject.toml"),
            "[tool.uv.workspace]\nmembers=['child']\n",
        )
        .unwrap();
        assert!(commands(t.path(), None, &change("sync", None)).is_err());
    }
    #[test]
    fn python_choice_is_only_passed_to_new_environments() {
        let root = tempfile::tempdir().unwrap();
        project(root.path());
        let mut request = change("create", None);
        request.python = Some(PathBuf::from("/chosen/python3.12"));
        let new = commands(root.path(), None, &request).unwrap();
        assert!(new[0]
            .windows(2)
            .any(|pair| pair == ["--python", "/chosen/python3.12"]));
        let existing = commands(root.path(), Some(&root.path().join(".venv")), &request).unwrap();
        assert!(!existing[0].iter().any(|arg| arg == "--python"));
    }
    #[cfg(unix)]
    #[test]
    fn external_metadata_and_lockfiles_are_rejected() {
        let t = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        project(t.path());
        std::fs::write(external.path().join("lock"), "user-owned").unwrap();
        std::os::unix::fs::symlink(external.path().join("lock"), t.path().join("uv.lock")).unwrap();
        assert!(commands(t.path(), None, &change("sync", None)).is_err());
        assert_eq!(
            std::fs::read_to_string(external.path().join("lock")).unwrap(),
            "user-owned"
        );
    }
    async fn finish(engine: &Engine) {
        timeout(Duration::from_secs(90), async {
            loop {
                let op = engine.snapshot().unwrap();
                if !["running", "cancelling"].contains(&op.status.as_str()) {
                    assert_eq!(op.status, "succeeded", "{:?}", op.logs);
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
    }
    #[tokio::test]
    #[ignore = "Requires uv and network; operates only in a temporary project"]
    async fn real_uv_project_round_trip() {
        let root = tempfile::tempdir().unwrap();
        crate::python::refresh(false).await.unwrap();
        let projects = Projects::default();
        let selected = projects.select(root.path().into()).unwrap();
        let engine = Engine::default();
        let request = |action, name| {
            let mut c = change(action, name);
            c.project = selected.id.clone();
            c
        };
        projects.start(&engine, request("create", None)).unwrap();
        finish(&engine).await;
        assert!(root.path().join(".venv/pyvenv.cfg").is_file());
        assert!(root.path().join("uv.lock").is_file());
        assert_eq!(
            projects.describe(&selected.id).unwrap().manager.as_deref(),
            Some("uv")
        );
        projects
            .start(&engine, request("install", Some("six")))
            .unwrap();
        finish(&engine).await;
        assert!(direct_packages(root.path())
            .unwrap()
            .contains(&"six".into()));
        let inventory = projects.inventory(&selected.id, false).await.unwrap();
        assert!(inventory.packages.iter().any(|p| p.name == "six"));
        projects
            .start(&engine, request("update", Some("six")))
            .unwrap();
        finish(&engine).await;
        projects
            .start(&engine, request("remove", Some("six")))
            .unwrap();
        finish(&engine).await;
        assert!(!direct_packages(root.path())
            .unwrap()
            .contains(&"six".into()));
        assert!(!std::fs::read_to_string(root.path().join("uv.lock"))
            .unwrap()
            .contains("name = \"six\""));
        assert!(!projects
            .inventory(&selected.id, false)
            .await
            .unwrap()
            .packages
            .iter()
            .any(|p| p.name == "six"));
        std::fs::write(root.path().join("requirements.txt"), "six\n").unwrap();
        let mut c = request("requirements", None);
        c.requirements = Some("requirements.txt".into());
        projects.start(&engine, c).unwrap();
        finish(&engine).await;
        assert!(direct_packages(root.path())
            .unwrap()
            .contains(&"six".into()));
        projects.disconnect(&selected.id, &engine).unwrap();
        assert!(root.path().join("uv.lock").is_file());
    }
}
