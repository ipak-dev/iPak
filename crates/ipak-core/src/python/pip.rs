//! Bootstrap pip for the selected base interpreter without overriding OS policy.
use super::*;
use crate::operations::{Action, Engine, Request};
#[derive(Debug, PartialEq)]
enum Bootstrap {
    MacPorts(String),
    Apt,
    EnsurePip(PathBuf),
}
fn plan(python: &Interpreter) -> Result<Bootstrap, String> {
    let mut version = python.version.split('.');
    let major = version.next().ok_or("Invalid Python version")?;
    let minor = version.next().ok_or("Invalid Python version")?;
    if major != "3" || minor.is_empty() || !minor.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid Python version".into());
    }
    if python.source == "MacPorts" {
        return Ok(Bootstrap::MacPorts(format!("py{major}{minor}-pip")));
    }
    if cfg!(target_os = "linux")
        && python.source == "System"
        && crate::managers::runtime::resolve("apt-get").is_some()
    {
        return Ok(Bootstrap::Apt);
    }
    Ok(Bootstrap::EnsurePip(PathBuf::from(&python.path)))
}
pub fn start(engine: &Engine, database: &Path, scope: &str, expected: &str) -> Result<u64, String> {
    let selected = selection(database, scope)?
        .selected
        .ok_or("Choose an installed Python first.")?;
    if selected != expected {
        return Err("The selected Python has changed. Try again.".into());
    }
    let interpreter = state()
        .lock()
        .unwrap()
        .interpreters
        .iter()
        .find(|p| p.path == selected)
        .cloned()
        .ok_or("Refresh Python installations first.")?;
    if interpreter.pip {
        return Err("pip is already installed for this Python.".into());
    }
    match plan(&interpreter)? {
        Bootstrap::MacPorts(package) => engine.start(Request {
            manager: "macports".into(),
            package,
            action: Action::Install,
        }),
        Bootstrap::Apt => engine.start(Request {
            manager: "apt".into(),
            package: "python3-pip".into(),
            action: Action::Install,
        }),
        Bootstrap::EnsurePip(executable) => engine.launch(
            Request {
                manager: "python-pip".into(),
                package: format!("Python {} pip", interpreter.version),
                action: Action::Install,
            },
            executable,
            vec![
                "-I".into(),
                "-m".into(),
                "ensurepip".into(),
                "--upgrade".into(),
            ],
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn macports_installs_pip_for_the_exact_python_version() {
        let python = Interpreter {
            path: "/opt/local/bin/python3.12".into(),
            version: "3.12.16".into(),
            source: "MacPorts".into(),
            pip: false,
        };
        assert_eq!(
            plan(&python).unwrap(),
            Bootstrap::MacPorts("py312-pip".into())
        );
        let mut invalid = python;
        invalid.version = "3.12;whoami".into();
        assert!(plan(&invalid).is_err());
    }
    #[test]
    fn standalone_bootstrap_uses_the_selected_executable() {
        let python = Interpreter {
            path: "/chosen/Python/python.exe".into(),
            version: "3.13.1".into(),
            source: "Python".into(),
            pip: false,
        };
        assert_eq!(
            plan(&python).unwrap(),
            Bootstrap::EnsurePip(PathBuf::from(&python.path))
        );
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Creates a disposable environment without pip and bootstraps only that environment"]
    async fn real_pip_bootstrap_is_scoped_to_a_disposable_interpreter() {
        refresh(false).await.unwrap();
        let base = selected(None, "test").unwrap();
        let root = tempfile::tempdir().unwrap();
        let env = root.path().join("environment");
        NATIVE
            .read(&ReadCommand::new(
                base,
                vec![
                    "-I".into(),
                    "-m".into(),
                    "venv".into(),
                    "--without-pip".into(),
                    env.to_string_lossy().into_owned(),
                ],
            ))
            .await
            .unwrap();
        let python = if cfg!(windows) {
            env.join("Scripts/python.exe")
        } else {
            env.join("bin/python")
        };
        let engine = Engine::default();
        engine
            .launch(
                Request {
                    manager: "python-pip".into(),
                    package: "pip".into(),
                    action: Action::Install,
                },
                python.clone(),
                vec![
                    "-I".into(),
                    "-m".into(),
                    "ensurepip".into(),
                    "--upgrade".into(),
                ],
            )
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(60), async {
            loop {
                let op = engine.snapshot().unwrap();
                if !["running", "cancelling"].contains(&op.status.as_str()) {
                    assert_eq!(op.status, "succeeded", "{:?}", op.logs);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
            }
        })
        .await
        .unwrap();
        let ReadOutput::Text(text) = NATIVE
            .read(&ReadCommand::new(
                python,
                vec!["-I".into(), "-m".into(), "pip".into(), "--version".into()],
            ))
            .await
            .unwrap()
        else {
            panic!("Missing pip output")
        };
        assert!(text.contains("environment"));
    }
}
