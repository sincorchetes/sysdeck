//! The locale the shell selects must reach the catalogs of the panel crates: each crate
//! has its own catalog, but `rust-i18n` keeps one current locale for all of them.
//! This test changes the process-wide locale, so it lives alone in its own test binary.

#![cfg(feature = "firewall")]

use sysdeck::registry;

fn firewall_title() -> String {
    registry::panels()
        .iter()
        .find(|p| p.id() == "firewall")
        .map(|p| p.title().into_owned())
        .expect("the firewall panel")
}

#[test]
fn the_shells_locale_reaches_the_panel_crates() {
    rust_i18n::set_locale("en-US");
    assert_eq!(firewall_title(), "Firewall");
    rust_i18n::set_locale("es-ES");
    assert_eq!(firewall_title(), "Cortafuegos");
}
