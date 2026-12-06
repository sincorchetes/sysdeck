//! The Users panel: the people of the machine and their groups, and making and deleting users
//! through AccountsService.

use sysdeck_panel::PanelView;

rust_i18n::i18n!("locales", fallback = "en-US");

mod accounts;
mod draw;
mod etc;
mod job;
mod model;
mod nixos;
mod panel;

/// Id that routes messages to this panel.
pub const ID: &str = "users";

pub fn panel() -> Box<dyn PanelView> {
    Box::new(panel::UsersPanel::new())
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    #[test]
    fn the_panel_is_named_and_titled() {
        let panel = panel();
        assert_eq!(panel.id(), ID);
        assert_eq!(t!("title", locale = "en-US"), "Users");
        assert_eq!(t!("title", locale = "es-ES"), "Usuarios");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }
}
