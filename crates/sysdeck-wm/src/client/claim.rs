//! Who has the keyboard to itself when several layers ask for it: what asks for a password goes
//! first, then the menu of the bar, and a layer that may not never does.

use super::ClientState;

/// What a layer that asks for the keyboard to itself may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    /// It asks for a password, or what to share: it goes before any other.
    Password,
    /// The menu of the bar: only while no one is asking for a password.
    Menu,
    /// Not allowed.
    Refused,
}

impl ClientState {
    /// What its layer called `namespace` may have of the keyboard.
    pub fn claim_for(&self, namespace: &str) -> Claim {
        if self.may_take_the_keyboard() {
            Claim::Password
        } else if self.may_take_the_keyboard_for_a_menu(namespace) {
            Claim::Menu
        } else {
            Claim::Refused
        }
    }
}

/// Of the layers that ask for the keyboard to itself, **from the oldest to the newest**, the one that
/// has it: the newest that asks for a password, or else the newest menu. **A password goes first
/// whichever opened first**: a menu that opens later does not take the keys from it.
pub fn holder<T>(layers: impl IntoIterator<Item = (Claim, T)>) -> Option<T> {
    let (mut password, mut menu) = (None, None);
    for (claim, layer) in layers {
        match claim {
            Claim::Password => password = Some(layer),
            Claim::Menu => menu = Some(layer),
            Claim::Refused => {}
        }
    }
    password.or(menu)
}

#[cfg(test)]
mod tests {
    use super::Claim::{Menu, Password, Refused};
    use super::*;
    use crate::client::BAR_MENU;

    #[test]
    fn the_newest_that_asks_for_a_password_has_the_keyboard() {
        assert_eq!(holder([(Password, 1), (Password, 2)]), Some(2));
        assert_eq!(holder([(Password, 1)]), Some(1));
    }

    #[test]
    fn a_password_goes_before_a_menu_whichever_opened_first() {
        assert_eq!(holder([(Password, 1), (Menu, 2)]), Some(1));
        assert_eq!(holder([(Menu, 1), (Password, 2)]), Some(2));
    }

    #[test]
    fn a_menu_has_the_keyboard_when_nothing_asks_for_a_password() {
        assert_eq!(holder([(Menu, 1)]), Some(1));
        assert_eq!(holder([(Menu, 1), (Menu, 2)]), Some(2));
        assert_eq!(holder([(Refused, 1), (Menu, 2), (Refused, 3)]), Some(2));
    }

    #[test]
    fn a_layer_that_is_refused_never_has_it() {
        assert_eq!(holder([(Refused, 1)]), None);
        assert_eq!(holder(Vec::<(Claim, u8)>::new()), None);
    }

    #[test]
    fn what_a_layer_may_have_comes_from_who_made_it_and_its_name() {
        let bar = ClientState::bar();
        assert_eq!(bar.claim_for(BAR_MENU), Menu);
        assert_eq!(bar.claim_for("sysdeck-bar"), Refused);
        assert_eq!(ClientState::agent().claim_for("sysdeck-polkit"), Password);
        assert_eq!(ClientState::shot().claim_for("anything"), Password);
        assert_eq!(ClientState::default().claim_for(BAR_MENU), Refused);
        assert_eq!(ClientState::notifier().claim_for(BAR_MENU), Refused);
    }
}
