//! The organizer: the machinery that starts the modules of a program in order and links them to the host, once per start.
//!
//! Copied out of the starter (the maker line): the starter keeps one job (read the input, hand it on) and reaches the organizer through a port.
//!
//! * [`Maker`], [`Makers`]: ONE module and what it needs; the one order they are made in.
//! * [`link`], [`link_all`], [`LinkedHost`]: the in-process link of a made module to the host and the handshake.
//!
//! Pattern: Registry of Abstract Factories (see [`Makers`]).

#![cfg(unix)]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]

pub mod maker;
pub mod maker_all;
pub mod maker_host;
pub mod maker_link;

pub use maker::{Maker, MakerError, Makers};
pub use maker_all::{LinkAllRefused, link_all};
pub use maker_host::{HostRefused, LinkedHost};
pub use maker_link::{LinkRefused, Linked, MakeRefused, Serves, Start, link};
