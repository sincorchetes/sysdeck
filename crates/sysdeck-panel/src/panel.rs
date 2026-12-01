use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;

use crate::{
    job::{Job, Message},
    shortcuts::ShortcutGroup,
};

/// Which part of the screen receives the navigation keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Work,
}

/// One section of the sidebar and the work area that goes with it.
///
/// The shell draws the sidebar entry, the bordered block and the help line; the panel
/// draws what goes inside the block and keeps its own state, scroll offset included.
pub trait PanelView {
    /// Stable name that routes messages to this panel; unique among panels.
    fn id(&self) -> &'static str;

    /// Localized title.
    fn title(&self) -> Cow<'static, str>;

    /// Nerd Font icon.
    fn icon(&self) -> &'static str;

    /// The help line shown while the work area has the focus.
    fn help(&self) -> Cow<'static, str> {
        t!("help_work")
    }

    /// Every key the panel answers to right now, grouped, for the help modal (`?`). The
    /// line at the bottom stays the short version; this is the whole list, and it may
    /// depend on what the panel is showing. A panel that says nothing is told so.
    fn shortcuts(&self) -> Vec<ShortcutGroup> {
        vec![]
    }

    /// Work to start when the program starts.
    fn on_start(&mut self) -> Vec<Job> {
        vec![]
    }

    /// Work to start the first time the panel is selected.
    fn on_open(&mut self) -> Vec<Job> {
        vec![]
    }

    /// Whether the panel is taking over the keyboard (typed text for a filter, or a
    /// detail view that closes on `Esc`). While it is, and the work area has the focus,
    /// the shell sends it every key, `q` and `Esc` included.
    fn captures_text(&self) -> bool {
        false
    }

    /// A key the shell did not take for itself, with the focus it arrived under.
    fn handle_key(&mut self, _code: KeyCode, _focus: Focus) -> Vec<Job> {
        vec![]
    }

    /// A message from one of this panel's jobs.
    fn apply(&mut self, _message: Message) {}

    /// Draws the content inside the block the shell drew around `area`.
    fn draw(&mut self, frame: &mut Frame, area: Rect);
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    /// A panel that overrides nothing but what the trait requires.
    struct Bare;

    impl PanelView for Bare {
        fn id(&self) -> &'static str {
            "bare"
        }

        fn title(&self) -> Cow<'static, str> {
            Cow::Borrowed("Bare")
        }

        fn icon(&self) -> &'static str {
            "*"
        }

        fn draw(&mut self, _frame: &mut Frame, _area: Rect) {}
    }

    #[test]
    fn the_default_help_names_the_basic_keys() {
        let help = Bare.help();
        for key in ["j/k", "h: back", "q: quit"] {
            assert!(help.contains(key), "{key:?} missing in {help:?}");
        }
    }

    #[test]
    fn by_default_a_panel_lists_no_shortcuts() {
        assert!(Bare.shortcuts().is_empty());
    }

    #[test]
    fn by_default_a_panel_starts_no_work_and_ignores_keys_and_messages() {
        let mut bare = Bare;
        assert!(bare.on_start().is_empty());
        assert!(bare.on_open().is_empty());
        assert!(!bare.captures_text());
        assert!(bare.handle_key(KeyCode::Char('r'), Focus::Work).is_empty());
        bare.apply(Box::new(1_u8));
        let mut term = Terminal::new(TestBackend::new(4, 2)).unwrap();
        term.draw(|f| bare.draw(f, f.area())).unwrap();
    }
}
