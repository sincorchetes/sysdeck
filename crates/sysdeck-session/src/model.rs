//! What the menu offers.

use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Lock,
    LogOut,
    Suspend,
    Hibernate,
    Reboot,
    PowerOff,
}

impl Choice {
    /// In the order of the menu, which is also the order of the numbers that choose them.
    pub const ALL: [Self; 6] = [
        Self::Lock,
        Self::LogOut,
        Self::Suspend,
        Self::Hibernate,
        Self::Reboot,
        Self::PowerOff,
    ];

    /// Whether the user is asked first: what closes programs or turns the machine off, and so
    /// loses what is not saved.
    pub fn asks_first(self) -> bool {
        matches!(self, Self::LogOut | Self::Reboot | Self::PowerOff)
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Lock => "\u{f023}",
            Self::LogOut => "\u{f08b}",
            Self::Suspend => "\u{f186}",
            Self::Hibernate => "\u{f2dc}",
            Self::Reboot => "\u{f021}",
            Self::PowerOff => "\u{f011}",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Lock => t!("lock"),
            Self::LogOut => t!("log_out"),
            Self::Suspend => t!("suspend"),
            Self::Hibernate => t!("hibernate"),
            Self::Reboot => t!("reboot"),
            Self::PowerOff => t!("power_off"),
        }
        .into_owned()
    }

    /// The question, for the ones that ask first.
    pub fn question(self) -> Option<String> {
        match self {
            Self::LogOut => Some(t!("ask_log_out").into_owned()),
            Self::Reboot => Some(t!("ask_reboot").into_owned()),
            Self::PowerOff => Some(t!("ask_power_off").into_owned()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_loses_work_asks_first_and_the_rest_does_not() {
        let asking: Vec<_> = Choice::ALL.into_iter().filter(|c| c.asks_first()).collect();
        assert_eq!(asking, [Choice::LogOut, Choice::Reboot, Choice::PowerOff]);
    }

    #[test]
    fn each_one_that_asks_has_a_question_and_the_others_have_none() {
        for choice in Choice::ALL {
            assert_eq!(
                choice.question().is_some(),
                choice.asks_first(),
                "{choice:?}"
            );
        }
    }

    #[test]
    fn each_has_an_icon_and_a_name_of_its_own() {
        let icons: std::collections::HashSet<_> = Choice::ALL.iter().map(|c| c.icon()).collect();
        let names: std::collections::HashSet<_> = Choice::ALL.iter().map(|c| c.label()).collect();
        assert_eq!((icons.len(), names.len()), (6, 6));
    }
}
