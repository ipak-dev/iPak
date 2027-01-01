use super::super::*;
pub(super) fn start(
    engine: &Engine,
    root: &Path,
    dir: Option<PathBuf>,
    change: Change,
) -> Result<u64, String> {
    let (python, args, label, action, venv) = match change.action.as_str() {
        "create" => {
            if dir.is_some() {
                return Err("A virtual environment already exists.".into());
            }
            (
                change
                    .python
                    .clone()
                    .or_else(system_python)
                    .ok_or("Install Python 3 before creating an environment.")?,
                vec![
                    "-I".into(),
                    "-m".into(),
                    "venv".into(),
                    root.join(".venv").to_string_lossy().into_owned(),
                ],
                ".venv".to_string(),
                Action::Install,
                false,
            )
        }
        "requirements" => {
            let selected = change.requirements.ok_or("Choose a requirements file.")?;
            if !requirements(root).contains(&selected) {
                return Err("Choose a detected requirements file.".into());
            }
            let path = confined_file(root, &root.join(&selected))?;
            let python = python_in(&dir.ok_or("Create a virtual environment first.")?);
            (
                python,
                vec![
                    "-I".into(),
                    "-m".into(),
                    "pip".into(),
                    "--isolated".into(),
                    "--disable-pip-version-check".into(),
                    "--no-input".into(),
                    "install".into(),
                    "--require-virtualenv".into(),
                    "-r".into(),
                    path.to_string_lossy().into_owned(),
                ],
                selected,
                Action::Install,
                true,
            )
        }
        "removeMany" => {
            let names = removal_names(change.packages)?;
            let label = format!("{} packages", names.len());
            let mut args: Vec<String> = [
                "-I",
                "-m",
                "pip",
                "--isolated",
                "--disable-pip-version-check",
                "--no-input",
                "uninstall",
                "--require-virtualenv",
                "-y",
                "--",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            args.extend(names);
            (
                python_in(&dir.ok_or("Create a virtual environment first.")?),
                args,
                label,
                Action::Remove,
                true,
            )
        }
        "install" | "remove" | "update" => {
            let name = change.package.ok_or("Enter a Python package name.")?;
            validate_name(&name)?;
            let action = match change.action.as_str() {
                "remove" => Action::Remove,
                "update" => Action::Update,
                _ => Action::Install,
            };
            let mut args: Vec<String> = [
                "-I",
                "-m",
                "pip",
                "--isolated",
                "--disable-pip-version-check",
                "--no-input",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            args.push(
                if action == Action::Remove {
                    "uninstall"
                } else {
                    "install"
                }
                .into(),
            );
            args.push("--require-virtualenv".into());
            if action == Action::Remove {
                args.push("-y".into());
            }
            if action == Action::Update {
                args.push("--upgrade".into());
            }
            args.push(name.clone());
            (
                python_in(&dir.ok_or("Create a virtual environment first.")?),
                args,
                name,
                action,
                true,
            )
        }
        _ => return Err("Unknown environment action.".into()),
    };
    if !python.is_file() {
        return Err("The environment Python executable is missing.".into());
    }
    engine.launch_project(
        Request {
            manager: "venv".into(),
            package: label,
            action,
        },
        python,
        args,
        root.to_path_buf(),
        venv,
    )
}
