//! The login screen of sysdeck: the steps of a login and how they are drawn. This crate is the
//! unprivileged side: it asks a [`backend::Backend`] to log someone in. That is our manager
//! ([`entry`]), which also says which sessions there are, or greetd ([`ipc`]), for which the
//! sessions come from `sysdeck_entry::catalog`, which only trusts places that root owns.

pub mod backend;
pub mod entry;
pub mod ipc;
pub mod login;
pub mod run;
pub mod screen;
pub mod view;

#[cfg(test)]
mod testing;

rust_i18n::i18n!("locales", fallback = "en-US");

#[cfg(test)]
mod tests {
    use sysdeck_testutil::assert_same_keys;

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
