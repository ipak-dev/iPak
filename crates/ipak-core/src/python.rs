//! Shared discovery of installed base interpreters and SQLite-backed choices.
pub mod pip;
use crate::managers::runtime::{ReadCommand, ReadOutput, ReadRunner, NATIVE};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Interpreter {
    pub path: String,
    pub version: String,
    pub source: String,
    pub pip: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Selection {
    pub interpreters: Vec<Interpreter>,
    pub selected: Option<String>,
}
#[derive(Default)]
struct State {
    database: Option<PathBuf>,
    interpreters: Vec<Interpreter>,
    scanned: bool,
}
static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static SCAN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::default()))
}
pub fn initialize(database: PathBuf) -> Result<(), String> {
    database_connection(&database)?;
    state().lock().unwrap().database = Some(database);
    Ok(())
}
fn database_connection(path: &Path) -> Result<rusqlite::Connection, String> {
    let db = crate::store::connect(path)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS python_choices(scope TEXT PRIMARY KEY, path TEXT NOT NULL);",
    )
    .map_err(|e| e.to_string())?;
    Ok(db)
}
fn saved(database: &Path, scope: &str) -> Result<Option<String>, String> {
    use rusqlite::OptionalExtension;
    database_connection(database)?
        .query_row(
            "SELECT path FROM python_choices WHERE scope=?1",
            [scope],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
}
pub fn choose(database: &Path, scope: &str, path: &str) -> Result<(), String> {
    if !state()
        .lock()
        .unwrap()
        .interpreters
        .iter()
        .any(|p| p.path == path)
    {
        return Err("Refresh the installed Python versions first.".into());
    }
    persist_choice(database, scope, path)
}
fn persist_choice(database: &Path, scope: &str, path: &str) -> Result<(), String> {
    database_connection(database)?.execute("INSERT INTO python_choices(scope,path) VALUES(?1,?2) ON CONFLICT(scope) DO UPDATE SET path=excluded.path",rusqlite::params![scope,path]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn selected(database: Option<&Path>, scope: &str) -> Option<PathBuf> {
    let items = state().lock().unwrap().interpreters.clone();
    if let Some(path) = database.and_then(|db| saved(db, scope).ok().flatten()) {
        if items.iter().any(|p| p.path == path) && Path::new(&path).is_file() {
            return Some(path.into());
        }
    }
    (if scope == "global" {
        items.iter().find(|p| p.pip).or(items.first())
    } else {
        items.first()
    })
    .map(|p| PathBuf::from(&p.path))
}
pub fn global() -> Option<PathBuf> {
    let database = state().lock().unwrap().database.clone();
    match database {
        Some(db) => selection(&db, "global").ok()?.selected.map(PathBuf::from),
        None => selected(None, "global"),
    }
}
pub fn selection(database: &Path, scope: &str) -> Result<Selection, String> {
    let selected = selected(Some(database), scope).map(|p| p.to_string_lossy().into_owned());
    if let Some(path) = &selected {
        if saved(database, scope)?.as_deref() != Some(path) {
            choose(database, scope, path)?;
        }
    }
    Ok(Selection {
        interpreters: state().lock().unwrap().interpreters.clone(),
        selected,
    })
}
fn python_name(name: &str) -> bool {
    let n = name.strip_suffix(".exe").unwrap_or(name);
    n == "python"
        || n == "python3"
        || n.strip_prefix("python3.")
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
}
fn scan_bin(dir: &Path, paths: &mut BTreeSet<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten().take(4096) {
            if python_name(&entry.file_name().to_string_lossy()) {
                paths.insert(entry.path());
            }
        }
    }
}
fn child_bins(root: &Path, paths: &mut BTreeSet<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(root) {
        for child in entries.flatten().take(256) {
            scan_bin(&child.path(), paths);
            scan_bin(&child.path().join("bin"), paths);
        }
    }
}
fn candidates() -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    if let Some(value) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&value) {
            if dir.is_absolute() {
                scan_bin(&dir, &mut paths);
            }
        }
    }
    for dir in [
        "/usr/bin",
        "/usr/local/bin",
        "/opt/local/bin",
        "/opt/homebrew/bin",
        "/bin",
    ] {
        scan_bin(Path::new(dir), &mut paths);
    }
    for dir in [
        "/Library/Frameworks/Python.framework/Versions",
        "/opt/local/Library/Frameworks/Python.framework/Versions",
        "/opt/homebrew/opt",
        "/usr/local/opt",
    ] {
        child_bins(Path::new(dir), &mut paths);
    }
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        for dir in [
            ".pyenv/versions",
            ".local/share/uv/python",
            "Library/Application Support/uv/python",
            "AppData/Roaming/uv/python",
            "AppData/Local/Programs/Python",
        ] {
            child_bins(&home.join(dir), &mut paths);
        }
        for dir in [
            "miniconda3/bin",
            "anaconda3/bin",
            "miniforge3/bin",
            ".local/bin",
        ] {
            scan_bin(&home.join(dir), &mut paths);
        }
    }
    if cfg!(windows) {
        for key in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Some(root) = std::env::var_os(key) {
                let root = PathBuf::from(root);
                child_bins(&root, &mut paths);
                child_bins(&root.join("Programs/Python"), &mut paths);
            }
        }
    }
    paths
}
fn source(path: &str) -> String {
    let p = path.to_ascii_lowercase().replace('\\', "/");
    if p.contains("/opt/local/") {
        "MacPorts"
    } else if p.contains("homebrew") || p.contains("/cellar/") {
        "Homebrew"
    } else if p.contains("uv/python") {
        "uv"
    } else if p.contains(".pyenv") {
        "pyenv"
    } else if p.contains("conda") || p.contains("miniforge") {
        "Conda"
    } else if p.contains("/usr/bin/") || p.contains("xcode") || p.contains("commandlinetools") {
        "System"
    } else {
        "Python"
    }
    .into()
}
const PROBE:&str="import sys,json,importlib.util; print(json.dumps({'path':sys.executable,'version':'.'.join(map(str,sys.version_info[:3])),'base':sys.prefix==sys.base_prefix,'pip':importlib.util.find_spec('pip') is not None}))";
#[derive(Deserialize)]
struct Probe {
    path: String,
    version: String,
    base: bool,
    pip: bool,
}
async fn probe(path: PathBuf) -> Option<Interpreter> {
    if !path.is_absolute() || !path.is_file() || std::fs::metadata(&path).ok()?.len() == 0 {
        return None;
    }
    let mut command = ReadCommand::new(path, vec!["-I".into(), "-c".into(), PROBE.into()]);
    command.timeout = std::time::Duration::from_secs(5);
    command.environment = crate::managers::EnvironmentPolicy {
        unset_prefixes: &["PYTHON"],
        unset_keys: &["VIRTUAL_ENV", "__PYVENV_LAUNCHER__"],
        ..Default::default()
    };
    let ReadOutput::Text(text) = NATIVE.read(&command).await.ok()? else {
        return None;
    };
    let data: Probe = serde_json::from_str(text.trim()).ok()?;
    if !data.base || !data.version.starts_with("3.") {
        return None;
    }
    let path = dunce::canonicalize(data.path)
        .ok()?
        .to_string_lossy()
        .into_owned();
    Some(Interpreter {
        source: source(&path),
        path,
        version: data.version,
        pip: data.pip,
    })
}
#[cfg(any(windows, test))]
fn windows_install_paths(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            line.split_once("REG_SZ")
                .map(|(_, v)| v.trim())
                .or_else(|| {
                    line.find(":\\")
                        .and_then(|i| line.get(i.saturating_sub(1)..))
                        .map(str::trim)
                })
        })
        .map(|value| value.trim_matches('"').to_string())
        .collect()
}
#[cfg(windows)]
async fn windows_paths(paths: &mut BTreeSet<PathBuf>) {
    // The launcher and PEP 514 registry also cover custom installation directories.
    for (binary, args) in [
        ("py.exe", vec!["-0p"]),
        ("reg.exe", vec!["query", r"HKCU\Software\Python", "/s"]),
        ("reg.exe", vec!["query", r"HKLM\Software\Python", "/s"]),
        (
            "reg.exe",
            vec!["query", r"HKLM\Software\WOW6432Node\Python", "/s"],
        ),
    ] {
        let mut command = ReadCommand::new(binary, args.into_iter().map(String::from).collect());
        command.timeout = std::time::Duration::from_secs(5);
        command.environment.values = &[("PYLAUNCHER_ALLOW_INSTALL", "0")];
        let Ok(ReadOutput::Text(text)) = NATIVE.read(&command).await else {
            continue;
        };
        for value in windows_install_paths(&text) {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                paths.insert(if path.is_dir() {
                    path.join("python.exe")
                } else {
                    path
                });
            }
        }
    }
}
pub async fn refresh(force: bool) -> Result<(), String> {
    let _guard = SCAN.lock().await;
    if !force && state().lock().unwrap().scanned {
        return Ok(());
    }
    let paths = tokio::task::spawn_blocking(candidates)
        .await
        .map_err(|_| "Could not discover Python installations.")?;
    #[cfg(windows)]
    let paths = {
        let mut paths = paths;
        windows_paths(&mut paths).await;
        paths
    };
    use futures_util::{stream, StreamExt};
    let paths: BTreeSet<_> = paths
        .into_iter()
        .filter_map(|path| dunce::canonicalize(path).ok())
        .collect();
    let probes = stream::iter(paths.into_iter().take(256))
        .map(probe)
        .buffer_unordered(4);
    futures_util::pin_mut!(probes);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(25);
    let mut items = Vec::new();
    while let Ok(Some(result)) = tokio::time::timeout_at(deadline, probes.next()).await {
        if let Some(item) = result {
            items.push(item);
        }
    }
    items.sort_by(|a, b| {
        let version = |s: &str| {
            s.split('.')
                .filter_map(|n| n.parse::<u32>().ok())
                .collect::<Vec<_>>()
        };
        let system = |p: &Interpreter| p.source == "System";
        system(a)
            .cmp(&system(b))
            .then_with(|| version(&b.version).cmp(&version(&a.version)))
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut seen = BTreeSet::new();
    items.retain(|p| {
        seen.insert(if cfg!(windows) {
            p.path.to_lowercase()
        } else {
            p.path.clone()
        })
    });
    let mut state = state().lock().unwrap();
    state.interpreters = items;
    state.scanned = true;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versioned_names_are_cross_platform_and_not_config_executables() {
        for name in ["python", "python3", "python3.12", "python3.14.exe"] {
            assert!(python_name(name));
        }
        for name in ["python3.12-config", "pythonw.exe", "python2", "python3.bad"] {
            assert!(!python_name(name));
        }
    }
    #[test]
    fn windows_launcher_and_registry_keep_paths_with_spaces() {
        let text = " -V:3.12 * C:\\Program Files\\Python312\\python.exe\n    ExecutablePath    REG_SZ    C:\\Users\\Name With Space\\Python\\python.exe";
        let paths = windows_install_paths(text);
        assert_eq!(paths.len(), 2);
        assert!(paths[0].contains("Program Files"));
        assert!(paths[1].contains("Name With Space"));
    }
    #[tokio::test]
    #[ignore = "Read-only discovery of installed interpreters"]
    async fn live_python_discovery() {
        refresh(true).await.unwrap();
        let items = state().lock().unwrap().interpreters.clone();
        assert!(!items.is_empty());
        for p in &items {
            assert!(Path::new(&p.path).is_absolute());
            assert!(p.version.starts_with("3."));
        }
        let data = tempfile::tempdir().unwrap();
        let database = data.path().join("choices.sqlite");
        for (index, scope) in ["global", "project-1:venv", "project-1:uv"]
            .iter()
            .enumerate()
        {
            let item = &items[index % items.len()];
            choose(&database, scope, &item.path).unwrap();
            assert_eq!(
                saved(&database, scope).unwrap().as_deref(),
                Some(item.path.as_str())
            );
            assert_eq!(
                selection(&database, scope).unwrap().selected.as_deref(),
                Some(item.path.as_str())
            );
        }
        assert!(choose(&database, "global", "/not-an-installed-python").is_err());
        println!("{items:?}");
    }
    #[test]
    fn sqlite_choices_are_scoped_and_do_not_modify_projects() {
        let t = tempfile::tempdir().unwrap();
        let db = t.path().join("data.sqlite");
        persist_choice(&db, "global", "one").unwrap();
        persist_choice(&db, "project-1:venv", "two").unwrap();
        assert_eq!(saved(&db, "global").unwrap().as_deref(), Some("one"));
        assert_eq!(
            saved(&db, "project-1:venv").unwrap().as_deref(),
            Some("two")
        );
        assert!(saved(&db, "project-2:uv").unwrap().is_none());
    }
}
