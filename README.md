# fs-core-module

The module host: the parent of the installed modules. It lists them (`installed`), starts, says `hello` to and ends their one service (`run`), and holds the update hook (`update`).

* Install folder: one folder per module, named like the module: `module.toml` (`name`, `version`), `service` (program file), optional `forms.toml` (`[[form]]` with `name`, `version`). The folder is passed in, never searched; every folder and file is opened once without following a link and judged on the open handle.
* The installed list is built on `Registry` and `LiveView` of `fs-core-registry` (rowed root 7a48f8d; the registry crate is identical at head e03a01f). Only `src/installed/list.rs` names it.
* `src/shared.rs` holds the one local value type (`ModuleName`), a wrapper over the kebab name of the contract crate, until the contract exports a `ModuleName`.
* This crate names no `fs-kernel-*` and no `fs-lib-*` crate itself. Known remaining: the connector crates (`fs-core-contract`, `fs-core-os`, `fs-core-connector`) still depend on `fs-kernel-types`, so it is in the lock file through them.
