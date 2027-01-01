//! Environment adapters share project grants, operation execution and inventory caching.
//! Add a provider here without changing project persistence or the operation engine.
use super::*;
use std::{future::Future, pin::Pin};
pub(super) mod uv;
mod venv;
type InventoryFuture<'a> = Pin<Box<dyn Future<Output = Result<Vec<Package>, String>> + Send + 'a>>;
pub(super) trait EnvironmentProvider: Sync {
    fn id(&self) -> &'static str;
    fn detect(&self, root: &Path, has_environment: bool) -> Result<bool, String>;
    fn available(&self) -> bool;
    fn issue(&self, _root: &Path) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn direct_packages(&self, _root: &Path) -> Result<Vec<String>, String> {
        Ok(vec![])
    }
    fn start(
        &self,
        engine: &Engine,
        root: &Path,
        dir: Option<PathBuf>,
        change: Change,
    ) -> Result<u64, String>;
    fn inventory<'a>(&self, python: &'a Path, outdated: bool) -> InventoryFuture<'a>;
}
struct Venv;
struct Uv;
impl EnvironmentProvider for Venv {
    fn id(&self) -> &'static str {
        "venv"
    }
    fn detect(&self, _root: &Path, has_environment: bool) -> Result<bool, String> {
        Ok(has_environment)
    }
    fn available(&self) -> bool {
        system_python().is_some()
    }

    fn start(
        &self,
        engine: &Engine,
        root: &Path,
        dir: Option<PathBuf>,
        change: Change,
    ) -> Result<u64, String> {
        venv::start(engine, root, dir, change)
    }
    fn inventory<'a>(&self, python: &'a Path, outdated: bool) -> InventoryFuture<'a> {
        Box::pin(read_packages(python, outdated))
    }
}
impl EnvironmentProvider for Uv {
    fn id(&self) -> &'static str {
        "uv"
    }
    fn detect(&self, root: &Path, has_environment: bool) -> Result<bool, String> {
        Ok(uv::detect(root, has_environment)?.as_deref() == Some("uv"))
    }
    fn available(&self) -> bool {
        uv::executable().is_some()
    }
    fn issue(&self, root: &Path) -> Result<Option<String>, String> {
        uv::issue(root)
    }
    fn direct_packages(&self, root: &Path) -> Result<Vec<String>, String> {
        uv::direct_packages(root)
    }

    fn start(
        &self,
        engine: &Engine,
        root: &Path,
        dir: Option<PathBuf>,
        change: Change,
    ) -> Result<u64, String> {
        uv::start(engine, root, dir.as_deref(), change)
    }
    fn inventory<'a>(&self, python: &'a Path, outdated: bool) -> InventoryFuture<'a> {
        Box::pin(uv::inventory(python, outdated))
    }
}
static PROVIDERS: [&'static dyn EnvironmentProvider; 2] = [&Uv, &Venv];
pub(super) fn registry(id: &str) -> Result<&'static dyn EnvironmentProvider, String> {
    PROVIDERS
        .iter()
        .copied()
        .find(|p| p.id() == id)
        .ok_or_else(|| "Unknown environment manager.".into())
}
pub(super) fn detect(root: &Path, has_environment: bool) -> Result<Option<String>, String> {
    for provider in PROVIDERS {
        if provider.detect(root, has_environment)? {
            return Ok(Some(provider.id().into()));
        }
    }
    Ok(None)
}
