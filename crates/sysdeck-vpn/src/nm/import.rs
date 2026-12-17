//! Making a VPN profile out of the file the VPN came with.

use sysdeck_core::vpn_import::{self, ImportError, MAX_FILE};

use super::*;
use crate::{model::clean, nm::Config};

/// What an import made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The profile that was saved.
    pub profile: String,
    pub name: String,
    /// What the file said that is not carried over.
    pub ignored: Vec<String>,
}

/// The path as the user wrote it: a leading `~/` is the home directory.
pub(super) fn expand(path: &str, home: Option<&std::ffi::OsStr>) -> std::path::PathBuf {
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => std::path::Path::new(home).join(rest),
        _ => path.into(),
    }
}

/// The text of a file that is a regular file and not larger than a VPN file is.
async fn read_text(path: &std::path::Path) -> Result<String, String> {
    let said = |e: std::io::Error| e.to_string();
    let info = tokio::fs::metadata(path).await.map_err(said)?;
    if !info.is_file() {
        return Err(rust_i18n::t!("import_not_a_file").into_owned());
    }
    if info.len() > MAX_FILE as u64 {
        return Err(explain(&ImportError::TooLarge));
    }
    let bytes = tokio::fs::read(path).await.map_err(said)?;
    String::from_utf8(bytes).map_err(|_| explain(&ImportError::NotRecognized))
}

/// What is wrong with a file, in words.
pub fn explain(error: &ImportError) -> String {
    use rust_i18n::t;
    match error {
        ImportError::TooLarge => t!("import_too_large"),
        ImportError::NotRecognized => t!("import_not_recognized"),
        ImportError::Missing(what) => t!("import_missing", what = clean(what)),
        ImportError::Bad(line, what) => t!("import_bad", line = line, what = word(what)),
        ImportError::Forbidden(name) => t!("import_forbidden", name = clean(name)),
        ImportError::Unsupported(what) => t!("import_unsupported", what = clean(what)),
        ImportError::TooMany(what) => t!("import_too_many", what = clean(what)),
        ImportError::Invalid => t!("import_invalid"),
    }
    .into_owned()
}

/// The short names the importer uses for what is wrong, in the user's language.
fn word(token: &str) -> String {
    use rust_i18n::t;
    match token {
        "key" => t!("import_word_key"),
        "address" => t!("import_word_address"),
        "port" => t!("import_word_port"),
        "number" => t!("import_word_number"),
        "endpoint" => t!("import_word_endpoint"),
        "path" => t!("import_word_path"),
        "value" => t!("import_word_value"),
        "section" => t!("import_word_section"),
        "line" => t!("import_word_line"),
        "before a section" => t!("import_word_before_a_section"),
        other => clean(other).into(),
    }
    .into_owned()
}

impl NetworkManager {
    /// Reads the VPN file at `path`, and saves the profile it makes. NetworkManager asks
    /// polkit whether the user may. A VPN with the name of one that exists is refused.
    pub(super) async fn import(&self, path: &str, keep: bool) -> Result<Report, String> {
        let path = expand(path, std::env::var_os("HOME").as_deref());
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let text = read_text(&path).await?;
        let imported = vpn_import::import(&stem, &text).map_err(|e| explain(&e))?;
        let imported = if keep {
            imported.password_to_keyring()
        } else {
            imported
        };
        self.save_imported(imported).await
    }

    /// Reads what the user filled in for a WireGuard VPN, and saves the profile it makes.
    pub(super) async fn create_wireguard(
        &self,
        name: &str,
        config: &Config,
    ) -> Result<Report, String> {
        let imported = vpn_import::wireguard(name, &config.0).map_err(|e| explain(&e))?;
        self.save_imported(imported).await
    }

    /// Saves a profile that was read. A VPN with the name of one that exists is refused.
    async fn save_imported(&self, imported: vpn_import::Imported) -> Result<Report, String> {
        let known = self
            .snapshot()
            .await
            .map_err(|_| rust_i18n::t!("unavailable").into_owned())?;
        if known.vpns.iter().any(|vpn| vpn.name == imported.name) {
            return Err(rust_i18n::t!("import_exists", name = imported.name).into_owned());
        }
        let added: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await
            .map_err(|e| describe(&e))?
            .call("AddConnection", &(imported.settings,))
            .await
            .map_err(|e| describe(&e))?;
        Ok(Report {
            profile: added.to_string(),
            name: imported.name,
            ignored: imported.ignored,
        })
    }
}
