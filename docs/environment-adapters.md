# Environment adapters

Project environments use `EnvironmentProvider` in `crates/ipak-core/src/projects/providers/mod.rs`. Each provider supplies a stable ID, detection, availability, mutation execution and inventory. Register a new implementation in `PROVIDERS`, ordered from specific project formats to generic virtual environments.

`Projects` owns native folder grants, SQLite connections and canonical path confinement. Providers never delete project directories. `Engine` owns process execution, output bounds, cancellation and a single operation slot. Multi-step operations keep that slot until every command finishes, and stop on cancellation or failure.

The venv provider uses its environment's Python and pip. The uv provider uses `uv add`, `uv remove` and `uv sync`, allowing uv to keep `pyproject.toml`, `uv.lock` and `.venv` synchronized. A new uv project runs `uv init --bare` followed by `uv sync`. Requirements import uses `uv add -r`. Inventory uses `uv pip list --python` because uv environments do not require pip.

An interrupted operation may leave partial changes. Refresh the inventory and use Sync environment to reconcile a uv project. No automatic rollback overwrites user files. Only direct default project dependencies can be removed through the UI. Optional dependencies and dependency groups remain visible but are not removable here yet. Poetry/Pipenv projects and uv workspaces are read-only until their dedicated adapters are supported.

Test a provider with temporary projects, command boundary tests and a real round trip. The uv integration test is intentionally opt-in because it downloads a small package. It must never use a contributor's own project.

```sh
cargo test -p ipak-core --locked
cargo test -p ipak-core --locked real_uv_project_round_trip -- --ignored
pnpm test
pnpm i18n:check
```

Keep provider-specific command construction in its module. Never run shell-composed commands, infer mutation targets from arbitrary frontend paths or bypass the shared operation engine. Add localized labels in every supported language when exposing another provider in the interface.

## Python interpreters

`crates/ipak-core/src/python.rs` owns base Python discovery and SQLite `python_choices`. Discovery checks versioned Python executables in PATH and standard system, MacPorts, Homebrew, Python.org, pyenv and uv directories. Windows additionally uses its Python launcher and PEP 514 registry entries. Each candidate is queried in isolated mode, virtual environments are excluded and canonical executable paths are deduplicated. Checks are bounded and cached until Refresh is requested.

Global pip and each project's provider have separate selection scopes. The global default prefers an interpreter with pip. New environments prefer a non-system interpreter and then the newest installed version. A single candidate is selected automatically. The UI shows a dropdown only when multiple interpreters are installed. Missing pip is indicated independently of Python availability.

Only environment creation receives the chosen interpreter. Existing venv and uv environments keep their own Python. uv may download Python according to its normal project settings when no suitable local installation exists. A Python stored in an arbitrary directory outside discovery locations must be on PATH to be discovered.
