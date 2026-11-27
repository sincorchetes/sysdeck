//! Locale selection. en-US is the official language; es-ES is secondary.

pub const DEFAULT_LOCALE: &str = "en-US";
pub const SECONDARY_LOCALE: &str = "es-ES";

/// Maps a system locale tag (`es_ES.UTF-8`, `es-MX`, `en_GB`...) to a supported catalog.
pub fn resolve_locale(tag: Option<&str>) -> &'static str {
    let lang = tag
        .and_then(|t| t.split(['_', '-', '.', '@']).next())
        .map(str::to_ascii_lowercase);
    match lang.as_deref() {
        Some("es") => SECONDARY_LOCALE,
        _ => DEFAULT_LOCALE,
    }
}

/// Detects the system locale and activates the matching catalog.
pub fn init() {
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_variants_map_to_es_es() {
        for tag in ["es", "es_ES", "es-ES", "es_MX.UTF-8", "ES"] {
            assert_eq!(resolve_locale(Some(tag)), SECONDARY_LOCALE, "{tag}");
        }
    }

    #[test]
    fn everything_else_falls_back_to_en_us() {
        for tag in [
            Some("en_US.UTF-8"),
            Some("fr_FR"),
            Some("C"),
            Some(""),
            None,
        ] {
            assert_eq!(resolve_locale(tag), DEFAULT_LOCALE, "{tag:?}");
        }
    }
}
