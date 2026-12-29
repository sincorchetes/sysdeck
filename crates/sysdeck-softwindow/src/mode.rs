//! What the window is opened as. The login screen is the only one: it is what the kiosk starts when
//! there is no GPU, in place of `sysdeck-window --greeter`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The login screen: `sysdeck-greeter` in the window.
    Greeter,
}

impl Mode {
    /// The program that runs in the window, found beside this one.
    pub fn program(self) -> &'static str {
        match self {
            Self::Greeter => "sysdeck-greeter",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Greeter => "sysdeck Login",
        }
    }

    /// The same name as the window that draws with the GPU, so that nothing that looks at it (the
    /// policy of the kiosk) has two to know.
    pub fn app_id(self) -> &'static str {
        match self {
            Self::Greeter => "sysdeck-greeter",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_screen_runs_the_greeter_as_the_other_window_does() {
        assert_eq!(Mode::Greeter.program(), "sysdeck-greeter");
        assert_eq!(Mode::Greeter.title(), "sysdeck Login");
        assert_eq!(Mode::Greeter.app_id(), "sysdeck-greeter");
    }
}
