//! What the window was opened as: the dashboard, a terminal or the launcher.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dashboard,
    Terminal,
    /// The launcher: the Apps module alone, which closes once something is started.
    Apps,
}

impl Mode {
    pub fn from_arguments(arguments: &[String]) -> Option<Self> {
        match arguments {
            [] => Some(Self::Dashboard),
            [only] if only == "--terminal" => Some(Self::Terminal),
            [only] if only == "--apps" => Some(Self::Apps),
            _ => None,
        }
    }

    /// What sysdeck is started with.
    pub fn arguments(self) -> Vec<String> {
        match self {
            Self::Dashboard => vec![],
            Self::Terminal => vec!["--terminal".to_owned()],
            Self::Apps => vec!["--apps".to_owned()],
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Dashboard => "sysdeck",
            Self::Terminal => "sysdeck Terminal",
            Self::Apps => "sysdeck Apps",
        }
    }

    pub fn app_id(self) -> &'static str {
        match self {
            Self::Dashboard => "sysdeck",
            Self::Terminal => "sysdeck-terminal",
            Self::Apps => "sysdeck-apps",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_terminal_flag_is_taken() {
        let given = |a: &[&str]| {
            Mode::from_arguments(&a.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        assert_eq!(given(&[]), Some(Mode::Dashboard));
        assert_eq!(given(&["--terminal"]), Some(Mode::Terminal));
        assert_eq!(given(&["--apps"]), Some(Mode::Apps));
        assert_eq!(given(&["--other"]), None);
        assert_eq!(given(&["--terminal", "x"]), None);
    }

    #[test]
    fn each_mode_starts_sysdeck_its_way() {
        assert!(Mode::Dashboard.arguments().is_empty());
        assert_eq!(Mode::Terminal.arguments(), ["--terminal"]);
        assert_ne!(Mode::Dashboard.app_id(), Mode::Terminal.app_id());
    }

    #[test]
    fn the_desktop_session_opens_the_window_only_in_ways_it_knows() {
        let config = include_str!("../../../data/session/niri.kdl");
        let mut opened = Vec::new();
        for (_, rest) in config
            .lines()
            .filter_map(|line| line.split_once("\"sysdeck-window\""))
        {
            let arguments: Vec<String> = rest
                .split(';')
                .next()
                .unwrap_or_default()
                .split_whitespace()
                .filter_map(|word| word.strip_prefix('"')?.strip_suffix('"'))
                .map(str::to_owned)
                .collect();
            opened.push(Mode::from_arguments(&arguments).expect("arguments it takes"));
        }
        assert!(opened.contains(&Mode::Terminal) && opened.contains(&Mode::Dashboard));
        assert!(opened.contains(&Mode::Apps));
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
