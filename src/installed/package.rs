//! The package data of one module: `module.toml` (who it is) and `forms.toml` (the forms it declares), read strictly.
//!
//! Pattern: Value Object with a strict Reader - text in, checked values out; an unknown key, a wrong type, a bad name or a breached bound is
//! a refusal with one stable word, never a half result.

use fs_core_value::{CheckedName as _, ModuleName};

/// The longest package file this host reads, in bytes.
pub const MAX_FILE: u64 = 64 * 1024;

/// The most forms one module declares.
pub const MAX_FORMS: usize = 256;

/// The longest version text, in bytes.
const MAX_VERSION: usize = 64;

/// What a module says of itself in `module.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The module name; it must be the name of its folder.
    pub name: ModuleName,
    /// The package version.
    pub version: String,
}

/// One form a module declares: the name and the version of the form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredForm {
    /// The form name (lower-case words with `-`, `.` or `_`).
    pub name: String,
    /// The form version.
    pub version: String,
}

/// Why package text was refused: one stable word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackageRefusal {
    /// Not TOML, or not valid UTF-8.
    Syntax,
    /// A key this format does not know.
    UnknownKey,
    /// A key is missing.
    Missing,
    /// A value has the wrong type.
    WrongType,
    /// A name does not have the form of a name.
    BadName,
    /// The `name` of `module.toml` is not the name of its folder.
    NameDiffers,
    /// A version does not have the form of a version.
    BadVersion,
    /// More forms than [`MAX_FORMS`], or one form twice.
    Forms,
}

impl PackageRefusal {
    /// The stable word of the refusal.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Syntax => "package-syntax",
            Self::UnknownKey => "package-unknown-key",
            Self::Missing => "package-key-missing",
            Self::WrongType => "package-wrong-type",
            Self::BadName => "package-bad-name",
            Self::NameDiffers => "package-name-differs",
            Self::BadVersion => "package-bad-version",
            Self::Forms => "package-forms",
        }
    }
}

fn table(bytes: &[u8]) -> Result<toml::Table, PackageRefusal> {
    let text = std::str::from_utf8(bytes).map_err(|_| PackageRefusal::Syntax)?;
    text.parse::<toml::Table>()
        .map_err(|_| PackageRefusal::Syntax)
}

fn only(table: &toml::Table, allowed: &[&str]) -> Result<(), PackageRefusal> {
    if table.keys().all(|k| allowed.contains(&k.as_str())) {
        Ok(())
    } else {
        Err(PackageRefusal::UnknownKey)
    }
}

fn text<'a>(table: &'a toml::Table, key: &str) -> Result<&'a str, PackageRefusal> {
    match table.get(key) {
        None => Err(PackageRefusal::Missing),
        Some(toml::Value::String(s)) => Ok(s),
        Some(_) => Err(PackageRefusal::WrongType),
    }
}

fn version(text: &str) -> Result<String, PackageRefusal> {
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+');
    let starts = text.chars().next().is_some_and(|c| c.is_ascii_digit());
    if text.len() <= MAX_VERSION && starts && text.chars().all(word) {
        Ok(text.to_owned())
    } else {
        Err(PackageRefusal::BadVersion)
    }
}

fn form_name(text: &str) -> Result<String, PackageRefusal> {
    let word =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-' | '_');
    let starts = text.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    if text.len() <= 128 && starts && text.chars().all(word) {
        Ok(text.to_owned())
    } else {
        Err(PackageRefusal::BadName)
    }
}

/// Reads `module.toml`: exactly the keys `name` and `version`; `name` must be `folder`.
///
/// # Errors
/// [`PackageRefusal`].
pub fn read_identity(bytes: &[u8], folder: &str) -> Result<Identity, PackageRefusal> {
    let table = table(bytes)?;
    only(&table, &["name", "version"])?;
    let name = ModuleName::parse(text(&table, "name")?).map_err(|_| PackageRefusal::BadName)?;
    if name.as_str() != folder {
        return Err(PackageRefusal::NameDiffers);
    }
    Ok(Identity {
        name,
        version: version(text(&table, "version")?)?,
    })
}

/// Reads `forms.toml`: a list `[[form]]` of tables with exactly the keys `name` and `version`; a form is named once.
///
/// # Errors
/// [`PackageRefusal`].
pub fn read_forms(bytes: &[u8]) -> Result<Vec<DeclaredForm>, PackageRefusal> {
    let table = table(bytes)?;
    only(&table, &["form"])?;
    let list = match table.get("form") {
        None => return Ok(Vec::new()),
        Some(toml::Value::Array(list)) => list,
        Some(_) => return Err(PackageRefusal::WrongType),
    };
    if list.len() > MAX_FORMS {
        return Err(PackageRefusal::Forms);
    }
    let mut forms: Vec<DeclaredForm> = Vec::with_capacity(list.len());
    for item in list {
        let toml::Value::Table(item) = item else {
            return Err(PackageRefusal::WrongType);
        };
        only(item, &["name", "version"])?;
        let form = DeclaredForm {
            name: form_name(text(item, "name")?)?,
            version: version(text(item, "version")?)?,
        };
        if forms.iter().any(|f| f.name == form.name) {
            return Err(PackageRefusal::Forms);
        }
        forms.push(form);
    }
    Ok(forms)
}
