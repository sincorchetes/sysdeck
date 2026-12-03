//! What the panels over PackageKit show while something is being done: a progress bar and, under
//! it, what the transaction has been telling. It is not the output of the package manager (which
//! PackageKit does not give): it is each phase and each package it names.

mod activity;
mod change;
mod confirm;
mod draw;
mod words;

pub use activity::{Activity, Asked};
pub use change::{follow, why_not};
pub use confirm::{Question, draw_confirm};

rust_i18n::i18n!("locales", fallback = "en-US");

#[cfg(test)]
mod tests {
    #[test]
    fn the_catalogs_have_the_same_keys() {
        sysdeck_testutil::assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
