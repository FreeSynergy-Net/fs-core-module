//! The module host of the new core: the parent of the installed modules.
//!
//! Pattern: Facade. It holds the list of installed modules ([`installed`]), the start, the hello handshake and the end of a module service
//! ([`run`]) and the update hook ([`update`]). It is the parent of its items; there is no host base crate above it.
//!
//! Unix first: the trusted open of the install folder and the sockets need Unix; the Windows part (named pipes) is a card.

#[cfg(unix)]
pub mod installed;
pub mod installed_list;
#[cfg(unix)]
pub mod run;
pub mod shared;
pub mod update;
