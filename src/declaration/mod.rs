//! The command declarations of a module: which commands a module offers, each with the kind it works on and its activity, read from the
//! module's own `catalog/commands.json`.
//!
//! Pattern: Port + Reader - [`CommandDeclarations`] is the narrow question a workflow runner asks ("what does this module declare for this
//! word?"); the installed list answers it by opening the file once through the trusted open and parsing it strictly. Nothing is cached,
//! so a replaced package is seen at once. Every doubt (unknown module, unreadable file, bad entry) is "no declaration", never a guess.

mod parse;
mod read;

use fs_core_value::{ActivityKind, CommandWord, KindName, ModuleName};

pub use parse::MAX_COMMANDS;

/// What a module declares for one command word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandDeclaration {
    /// The command word (the part of the capability after the dot).
    pub word: CommandWord,
    /// The kind of object the command works on.
    pub kind: KindName,
    /// The activity the command performs on that kind (a word of the closed list; an entry with another word is not a declaration).
    pub activity: ActivityKind,
}

/// The question a workflow runner asks of the installed modules.
pub trait CommandDeclarations {
    /// The declaration of `word` in `module`; none when the module is unknown, its file cannot be read or is not valid, or the word is
    /// not declared there.
    fn declaration(&self, module: &ModuleName, word: &CommandWord) -> Option<CommandDeclaration>;
}
