//! Global pip uses an installed base interpreter, independently of selected projects.
use super::runtime::ReadCommand;
use super::{mutation, Adapter, AdapterFuture, Capabilities, Context, Metadata, Scope};
use crate::{
    operations::{Action, Request},
    projects::{read_packages, validate_name, Package},
};
use serde::Serialize;
use std::path::PathBuf;
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalPip {
    pub python: String,
    pub python_version: String,
    pub version: String,
    pub packages: Vec<Package>,
    pub outdated: Vec<Package>,
    pub issue: Option<String>,
}
pub(crate) fn global_python() -> Option<PathBuf> {
    crate::python::global()
}
pub async fn inspect(outdated: bool) -> Result<GlobalPip, String> {
    crate::python::refresh(false).await?;
    let python =
        global_python().ok_or("Install Python 3 with pip to connect the global manager.")?;
    let packages = read_packages(&python, false).await?;
    let version = packages
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("pip"))
        .map(|p| p.version.clone())
        .ok_or("pip is not installed for the detected global Python.")?;
    let python_version = super::runtime::output(&python, &["-I", "--version"]).await?;
    let (outdated, issue) = if outdated {
        match read_packages(&python, true).await {
            Ok(p) => (p, None),
            Err(e) => (vec![], Some(e)),
        }
    } else {
        (vec![], None)
    };
    Ok(GlobalPip {
        python: python.to_string_lossy().into_owned(),
        python_version: python_version.trim().into(),
        version,
        packages,
        outdated,
        issue,
    })
}
fn arguments(action: Action, name: &str) -> Result<Vec<String>, String> {
    validate_name(name)?;
    if action == Action::ManagerUpdate && name != "pip" {
        return Err("Only pip can be updated as this manager.".into());
    }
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
    if action == Action::Remove {
        args.push("-y".into());
    } else {
        args.push("--no-user".into());
    }
    if matches!(action, Action::Update | Action::ManagerUpdate) {
        args.push("--upgrade".into());
    }
    args.extend(["--".into(), name.into()]);
    Ok(args)
}
async fn manager() -> crate::Manager {
    let mut manager = META.status();
    match inspect(false).await {
        Ok(pip) => {
            manager.available = true;
            manager.version = Some(format!("pip {} · {}", pip.version, pip.python_version));
            manager.package_count = pip.packages.len();
        }
        Err(error) => manager.error = Some(error),
    }
    manager
}

pub struct Pip;
static META: Metadata = Metadata {
    id: "pip",
    name: "pip",
    binary: "python",
    platforms: &["macos", "linux", "windows"],
    install_url: "https://pip.pypa.io/en/stable/installation/",
    capabilities: Capabilities {
        search: false,
        ..Capabilities::SYSTEM
    },
    scope: Scope::GlobalPython,
};
impl Adapter for Pip {
    fn metadata(&self) -> &'static Metadata {
        &META
    }
    fn inventory_command(&self, _: Context) -> ReadCommand {
        ReadCommand::new(
            "python",
            super::strings(&[
                "-I",
                "-m",
                "pip",
                "--isolated",
                "--disable-pip-version-check",
                "list",
                "--format=json",
            ]),
        )
        .inventory()
    }
    fn parse_inventory(&self, text: &str) -> Result<Vec<crate::InstalledPackage>, String> {
        let packages: Vec<Package> =
            serde_json::from_str(text).map_err(|_| "Unrecognized pip inventory")?;
        Ok(packages
            .iter()
            .map(|p| super::installed("pip", &p.name, &p.version))
            .collect())
    }
    fn search_commands(&self, _: &str) -> Vec<ReadCommand> {
        vec![]
    }
    fn parse_search(&self, _: &str, _: &str) -> Result<Vec<crate::catalog::Package>, String> {
        Err("Global pip uses its dedicated interpreter workspace".into())
    }
    fn updates_command(&self) -> Option<ReadCommand> {
        None
    }
    fn parse_updates(&self, _: &str) -> Result<Vec<crate::catalog::Update>, String> {
        Err("Global pip updates use the selected interpreter inventory".into())
    }
    fn plan(&self, request: &Request, _: Context) -> Result<crate::OperationPlan, String> {
        Ok(mutation(
            "python",
            arguments(request.action, &request.package)?,
            false,
        ))
    }
    fn environment(&self) -> super::EnvironmentPolicy {
        super::EnvironmentPolicy {
            unset_prefixes: &["PIP_", "PYTHON"],
            unset_keys: &["VIRTUAL_ENV", "__PYVENV_LAUNCHER__"],
            ..super::EnvironmentPolicy::default()
        }
    }
    fn resolve_command(&self, binary: &str) -> Option<PathBuf> {
        if binary == "python" {
            global_python()
        } else {
            None
        }
    }
    fn detect<'a>(
        &'a self,
        _: Context,
    ) -> AdapterFuture<'a, (crate::Manager, Vec<crate::InstalledPackage>)> {
        Box::pin(async { (manager().await, vec![]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn global_commands_do_not_enter_environments_or_override_os_policy() {
        for action in [
            Action::Install,
            Action::Update,
            Action::Remove,
            Action::ManagerUpdate,
        ] {
            let args = arguments(action, "pip").unwrap();
            assert_eq!(&args[..3], ["-I", "-m", "pip"]);
            assert!(!args.iter().any(|a| a == "--break-system-packages"
                || a == "--user"
                || a == "--require-virtualenv"));
        }
        assert!(arguments(Action::Install, "--target").is_err());
        assert!(arguments(Action::ManagerUpdate, "requests").is_err());
    }
}
