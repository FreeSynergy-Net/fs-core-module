# fs-core-module

The module host: the parent of the installed modules. It lists them (`installed`), starts, says `hello` to and ends their one service (`run`), and holds the update hook (`update`).

* Install folder: one folder per module, named like the module: `module.toml` (`name`, `version`), `service` (program file), optional `forms.toml` (`[[form]]` with `name`, `version`). The folder is passed in, never searched; every folder and file is opened once without following a link and judged on the open handle.
* The installed list is built on `Registry` and `LiveView` of `fs-core-registry` (rowed root 7a48f8d; the registry crate is identical at head e03a01f). Only `src/installed/list.rs` names it.

* This crate names no `fs-kernel-*` and no `fs-lib-*` crate; values and the registry come from `fs-core-value` and `fs-core-registry`, the contract from the connector workspace.
