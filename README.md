# fs-core-module

The module host: the parent of the installed modules. It lists them (`installed`), starts, says `hello` to and ends their one service (`run`), and holds the update hook (`update`).

* Install folder: one folder per module, named like the module: `module.toml` (`name`, `version`), `service` (program file), optional `forms.toml` (`[[form]]` with `name`, `version`). The folder is passed in, never searched; every folder and file is opened once without following a link and judged on the open handle.
* `src/installed_list.rs` is a MINIMAL local list (revision, entry log, view). It will be replaced by the registry repo `fs-core-registry` when that has a head; it is not a second registry design.
* `src/shared.rs` holds the one local value type (`ModuleName`) until the contract crate of the connector offers one.
* This crate names no `fs-kernel-*` and no `fs-lib-*` crate itself. Known remaining: the connector crates (`fs-core-contract`, `fs-core-os`, `fs-core-connector`) still depend on `fs-kernel-types`, so it is in the lock file through them.
