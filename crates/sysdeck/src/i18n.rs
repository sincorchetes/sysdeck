//! Locale selection. en-US is the official language; es-ES is secondary.

pub use sysdeck_core::locale::{DEFAULT_LOCALE, SECONDARY_LOCALE, resolve_locale};

/// Detects the system locale and activates the matching catalog.
pub fn init() {
    rust_i18n::set_locale(resolve_locale(sys_locale::get_locale().as_deref()));
}
