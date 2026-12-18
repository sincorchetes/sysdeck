//! What the keyring takes from the files that other password managers export
//! (`docs/design/keyring.md`, "Importing from other managers"): entries of the vault, and the
//! count of what the vault has no place for. No D-Bus, no graphics, no files: the caller reads
//! the file (at most [`MAX_FILE`] bytes) and wipes it afterwards.
//!
//! The file comes from outside, so it is untrusted: its size, the number of rows and every text
//! are bounded before they are kept, and what is not what it says is an [`Error`] with the place,
//! never a panic. Passwords and notes are held in memory that is wiped when it is dropped.

mod bitwarden;
mod bitwarden_encrypted;
mod build;
mod credentials;
mod csv;
mod csv_bitwarden;
mod csv_lastpass;
mod keepass_csv;
mod keepass_kdbx;
mod keepass_xml;
mod onepassword;

pub use credentials::{Credentials, MAX_KEY_FILE};
pub use keepass_kdbx::{Derivation, derivation as kdbx_derivation};

use sysdeck_vault::{Entry, limits::MAX_ENTRIES};

/// Largest file that is read.
pub const MAX_FILE: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    BitwardenJson,
    BitwardenCsv,
    /// The JSON that Bitwarden protects with a password.
    BitwardenEncryptedJson,
    LastPassCsv,
    /// KDBX 3 and 4, which KeePass, KeePassXC and Passbolt write.
    KeePassKdbx,
    /// The CSV that KeePass and KeePassXC export.
    KeePassCsv,
    /// The XML that KeePass exports.
    KeePassXml,
    /// `.1pux`, the export of 1Password.
    OnePasswordPux,
}

impl Format {
    /// The name the user sees.
    pub fn name(self) -> &'static str {
        match self {
            Self::BitwardenJson => "Bitwarden (JSON)",
            Self::BitwardenCsv => "Bitwarden (CSV)",
            Self::BitwardenEncryptedJson => "Bitwarden (encrypted JSON)",
            Self::LastPassCsv => "LastPass (CSV)",
            Self::KeePassKdbx => "KeePass (KDBX)",
            Self::KeePassCsv => "KeePass (CSV)",
            Self::KeePassXml => "KeePass (XML)",
            Self::OnePasswordPux => "1Password (1pux)",
        }
    }
}

/// What the vault has no place for, counted, so that nothing is dropped without a word.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftOut {
    /// Cards, identities and the other types that are not a login or a note.
    pub other_types: usize,
    /// Entries that do not fit the limits of the vault (too long, not a code that can be made).
    pub unusable: usize,
}

#[derive(Debug)]
pub struct Imported {
    pub format: Format,
    /// To be added: no ids and no times yet.
    pub entries: Vec<Entry>,
    pub left_out: LeftOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file is longer than [`MAX_FILE`].
    TooBig(usize),
    /// It is not one of the formats that are read.
    NotRecognised,
    /// An export that is protected with a password, which is not read here.
    Encrypted,
    /// The file is protected and no password (or key file) was given: the caller asks for it.
    NeedsPassword,
    /// The password (or key file) given does not open the file.
    WrongPassword,
    /// A KDBX 3 file has no MAC: a wrong password and a damaged file both end in a bad padding,
    /// and nothing tells which. Both causes are said.
    DecryptOrPaddingFailure,
    /// It says what it is, and is not whole: the place and the reason.
    Malformed(String),
    /// More entries than a vault holds (the number is said, nothing is cut).
    TooMany(usize),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooBig(size) => write!(f, "the file is too big ({size} bytes)"),
            Self::NotRecognised => f.write_str("it is not a file of a format that is read"),
            Self::Encrypted => f.write_str("the export is protected with a password"),
            Self::NeedsPassword => f.write_str("the file is protected: a password is needed"),
            Self::WrongPassword => f.write_str("that password does not open the file"),
            Self::DecryptOrPaddingFailure => {
                f.write_str("that password does not open the file, or the file is damaged")
            }
            Self::Malformed(place) => write!(f, "the file is not whole: {place}"),
            Self::TooMany(count) => write!(
                f,
                "it has {count} entries and a vault holds {MAX_ENTRIES} at most"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The format that a file looks like it is, by its beginning.
pub fn detect(bytes: &[u8]) -> Option<Format> {
    if keepass_kdbx::looks_like(bytes) {
        return Some(Format::KeePassKdbx);
    }
    if onepassword::looks_like(bytes) {
        return Some(Format::OnePasswordPux);
    }
    detect_text(bytes)
}

fn detect_text(bytes: &[u8]) -> Option<Format> {
    let text = std::str::from_utf8(bytes.get(..bytes.len().min(4096))?)
        .or_else(|error| std::str::from_utf8(&bytes[..error.valid_up_to()]))
        .ok()?;
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with('{') {
        return Some(if bitwarden_encrypted::looks_like(text) {
            Format::BitwardenEncryptedJson
        } else {
            Format::BitwardenJson
        });
    }
    if keepass_xml::looks_like(text) {
        return Some(Format::KeePassXml);
    }
    let header = text.lines().next()?.to_ascii_lowercase();
    if header.contains("login_uri") && header.contains("login_username") {
        Some(Format::BitwardenCsv)
    } else if keepass_csv::looks_like(&header) {
        Some(Format::KeePassCsv)
    } else if header.contains("grouping") && header.starts_with("url,") {
        Some(Format::LastPassCsv)
    } else {
        None
    }
}

/// The entries of a file, of the format it says or `format` if it is given, for a file that is
/// not protected.
pub fn read(bytes: &[u8], format: Option<Format>) -> Result<Imported, Error> {
    read_with(bytes, format, &Credentials::default())
}

/// The same, with the password and the key file that open a protected file.
pub fn read_with(
    bytes: &[u8],
    format: Option<Format>,
    credentials: &Credentials,
) -> Result<Imported, Error> {
    if bytes.len() > MAX_FILE {
        return Err(Error::TooBig(bytes.len()));
    }
    let format = format
        .or_else(|| detect(bytes))
        .ok_or(Error::NotRecognised)?;
    let (entries, left_out) = match format {
        Format::KeePassKdbx => keepass_kdbx::read(bytes, credentials)?,
        Format::OnePasswordPux => onepassword::read(bytes)?,
        text_format => {
            let text = std::str::from_utf8(bytes)
                .map_err(|e| Error::Malformed(format!("not text (byte {})", e.valid_up_to())))?;
            let text = text.trim_start_matches('\u{feff}');
            match text_format {
                Format::BitwardenJson => bitwarden::read(text)?,
                Format::BitwardenCsv => csv_bitwarden::read(text)?,
                Format::BitwardenEncryptedJson => bitwarden_encrypted::read(text, credentials)?,
                Format::LastPassCsv => csv_lastpass::read(text)?,
                Format::KeePassCsv => keepass_csv::read(text)?,
                Format::KeePassXml => keepass_xml::read(text)?,
                Format::KeePassKdbx | Format::OnePasswordPux => unreachable!("read as bytes"),
            }
        }
    };
    if entries.len() > MAX_ENTRIES {
        return Err(Error::TooMany(entries.len()));
    }
    Ok(Imported {
        format,
        entries,
        left_out,
    })
}

#[cfg(test)]
mod edge_tests;
#[cfg(test)]
mod tests;
