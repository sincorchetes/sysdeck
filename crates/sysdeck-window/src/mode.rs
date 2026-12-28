//! What the window was opened as: the dashboard, a terminal, the launcher or one panel.

mod cli;
mod panel;

pub use cli::{from_env, read};
pub use panel::Panel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dashboard,
    Terminal,
    /// The launcher: the Apps module alone, which closes once something is started.
    Apps,
    /// The session menu: lock, log out, suspend, reboot and power off, in a small window.
    Power,
    /// One panel alone, as the bar of the desktop asks for its settings (`--panel wifi`).
    Panel(Panel),
    /// The login screen, shown by a kiosk compositor that greetd starts.
    Greeter,
}

impl Mode {
    /// The program that runs in the window, found beside this one.
    pub fn program(self) -> &'static str {
        match self {
            Self::Greeter => "sysdeck-greeter",
            _ => "sysdeck",
        }
    }

    /// What the program is started with.
    pub fn arguments(self) -> Vec<String> {
        match self {
            Self::Dashboard | Self::Greeter => vec![],
            Self::Terminal => vec!["--terminal".to_owned()],
            Self::Apps => vec!["--apps".to_owned()],
            Self::Power => vec!["--power".to_owned()],
            Self::Panel(panel) => vec!["--panel".to_owned(), panel.key().to_owned()],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "sysdeck",
            Self::Terminal => "sysdeck Terminal",
            Self::Apps => "sysdeck Apps",
            Self::Power => "sysdeck Session",
            Self::Greeter => "sysdeck Login",
            Self::Panel(panel) => panel.title(),
        }
    }

    /// The width and height the window asks to open with. The launcher is a small one.
    pub fn size(self) -> (u32, u32) {
        match self {
            Self::Apps => (640, 420),
            Self::Power => (360, 260),
            _ => (1100, 720),
        }
    }

    /// Whether the window has the clipboard of the session. The login screen has none: nothing
    /// that is typed there is for another program, and looking for one is what made its
    /// compositor start an X server (`docs/design/login.md`).
    pub fn has_clipboard(self) -> bool {
        self != Self::Greeter
    }

    pub fn app_id(self) -> &'static str {
        match self {
            Self::Dashboard => "sysdeck",
            Self::Terminal => "sysdeck-terminal",
            Self::Apps => "sysdeck-apps",
            Self::Power => "sysdeck-power",
            Self::Greeter => "sysdeck-greeter",
            Self::Panel(panel) => panel.app_id(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_screen_alone_has_no_clipboard() {
        assert!(!Mode::Greeter.has_clipboard());
        for mode in [Mode::Dashboard, Mode::Terminal, Mode::Apps, Mode::Power] {
            assert!(mode.has_clipboard(), "{mode:?}");
        }
    }

    #[test]
    fn each_panel_runs_sysdeck_and_opens_in_the_big_window() {
        for panel in Panel::ALL {
            let mode = Mode::Panel(panel);
            assert_eq!(mode.program(), "sysdeck");
            assert_eq!(mode.size(), (1100, 720));
        }
    }

    #[test]
    fn only_the_launcher_and_the_session_menu_are_small() {
        assert_eq!(Mode::Apps.size(), (640, 420));
        assert_eq!(Mode::Power.size(), (360, 260));
        for mode in [Mode::Dashboard, Mode::Terminal, Mode::Greeter] {
            assert_eq!(mode.size(), (1100, 720));
        }
    }

    #[test]
    fn each_mode_starts_sysdeck_its_way() {
        assert!(Mode::Dashboard.arguments().is_empty());
        assert_eq!(Mode::Terminal.arguments(), ["--terminal"]);
        assert_eq!(Mode::Power.arguments(), ["--power"]);
        assert_ne!(Mode::Dashboard.app_id(), Mode::Terminal.app_id());
        // The window manager floats and toggles the small windows by these names.
        assert_eq!(Mode::Apps.app_id(), "sysdeck-apps");
        assert_eq!(Mode::Power.app_id(), "sysdeck-power");
    }

    #[test]
    fn the_login_screen_runs_the_greeter_with_nothing_else_and_the_rest_run_sysdeck() {
        assert_eq!(Mode::Greeter.program(), "sysdeck-greeter");
        assert!(Mode::Greeter.arguments().is_empty());
        for mode in [Mode::Dashboard, Mode::Terminal, Mode::Apps, Mode::Power] {
            assert_eq!(mode.program(), "sysdeck");
        }
    }

    #[test]
    fn each_mode_has_its_desktop_file() {
        for (mode, entry) in [
            (
                Mode::Dashboard,
                include_str!("../../../data/desktop/sysdeck.desktop"),
            ),
            (
                Mode::Terminal,
                include_str!("../../../data/desktop/sysdeck-terminal.desktop"),
            ),
        ] {
            let command = [vec!["sysdeck-window".to_owned()], mode.arguments()].concat();
            let line = format!("Exec={}\n", command.join(" "));
            assert!(entry.contains(&line), "{entry}");
        }
    }
}
