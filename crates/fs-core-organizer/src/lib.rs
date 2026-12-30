//! The organizer: the machinery that starts the modules of a program in order and links them to the host, once per start.
//!
//! Copied out of the starter (the organizer line): the starter keeps one job (read the input, hand it on) and reaches the organizer through a port.
//!
//! * [`Organizer`], [`Organizers`]: ONE module and what it needs; the one order they are made in.
//! * [`Organize`]: the contract the starter reaches the organizer through (one call per start).
//! * [`link`], [`link_all`], [`LinkedHost`]: the in-process link of a made module to the host and the handshake.
//!
//! Pattern: Registry of Abstract Factories (see [`Organizers`]).

#![cfg(unix)]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]

pub mod organize;
pub mod organizer;
pub mod organizer_all;
pub mod organizer_folder;
pub mod organizer_host;
pub mod organizer_link;

pub use organize::{Organize, StartRefused};
pub use organizer::{Organizer, OrganizerError, Organizers};
pub use organizer_all::{LinkAllRefused, link_all};
pub use organizer_folder::{FolderRefused, FolderRule};
pub use organizer_host::{HostRefused, LinkedHost};
pub use organizer_link::{LinkRefused, Linked, OrganizeRefused, Serves, Start, link};
