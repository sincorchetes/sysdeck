//! The login screen of sysdeck, without its screen: what it says to greetd, the sessions it
//! offers and the steps of a login. greetd does the privileged part (PAM, the session in logind,
//! starting the session); this crate is the unprivileged side that asks it to.

pub mod ipc;
pub mod login;
pub mod run;
pub mod screen;
pub mod sessions;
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
