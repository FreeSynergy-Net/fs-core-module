# Changelog

## 0.1.0

The module host of the core: it lists the installed modules from a named install folder (trusted open, no link followed, owner and mode checked), reads their declared forms, starts the one service of a module when asked (cold wait, level handshake over the connector, a stamp from the caller's `Mint`), ends it, and carries the update hook (notice a replaced package, ask the old service to save, let the new one start).

- The command declarations of a module (`CommandDeclaration`, the `CommandDeclarations` port): word, kind and activity (a word of the closed `ActivityKind` list; an unknown word leaves the entry out) read from `catalog/commands.json` through the trusted open (no link followed, plain file only, 64 KiB cap, strict JSON); a capability twice refuses the file.
- `Installed::open_handle` reads the install folder from a handle the caller opened once (judged again: a folder, this owner, not writable by others); `Installed::open` opens the path and calls the same code, and every read and recheck goes through the one handle.
- `programs`: `declared_programs` turns (folder name, `program.toml` text) pairs of a verified package into sorted program names (folder equals name, no duplicate, at most 64, each text at most 64 KiB, any refusal refuses the whole call), `Installed::programs` lists the program folders of the install folder through the judged handle, and `compare_programs` names what the install folder has that the declaration does not (and the reverse); written with AI assistance (Claude).
- The installed list is a list of `fs-core-registry` with a live view.
- The host takes `&self` and is `Send + Sync`: one lock per module, two modules start in parallel, two callers of one module cause one start.
- A start is retried on "text file busy" only, bounded by data.
- The service is started with a cleared environment and only named keys; `stop` goes through a pidfd and checks the program image.
