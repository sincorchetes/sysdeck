use crossterm::event::KeyCode;

use sysdeck_core::firewall::FirewallStatus;

use crate::panel::Panel;

/// State of data that is fetched asynchronously over D-Bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(String),
}

// A derive would add a `T: Default` bound that the payloads do not satisfy.
#[allow(clippy::derivable_impls)]
impl<T> Default for Load<T> {
    fn default() -> Self {
        Self::Loading
    }
}

/// Results sent to the UI loop by background D-Bus tasks.
#[derive(Debug)]
pub enum Msg {
    Firewall(Result<FirewallStatus, String>),
}

#[derive(Debug, Default)]
pub struct App {
    selected: usize,
    pub should_quit: bool,
    pub firewall: Load<FirewallStatus>,
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn selected(&self) -> Panel {
        Panel::ALL[self.selected]
    }

    pub fn next(&mut self) {
        self.selected = (self.selected + 1) % Panel::ALL.len();
    }

    pub fn prev(&mut self) {
        self.selected = (self.selected + Panel::ALL.len() - 1) % Panel::ALL.len();
    }

    pub fn quit(&mut self) {
        self.should_quit = true;
    }

    /// Applies a background task result to the application state.
    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Firewall(Ok(status)) => self.firewall = Load::Ready(status),
            Msg::Firewall(Err(e)) => self.firewall = Load::Failed(e),
        }
    }

    /// Applies a key press to the application state.
    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => self.quit(),
            KeyCode::Down | KeyCode::Char('j') => self.next(),
            KeyCode::Up | KeyCode::Char('k') => self.prev(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_core::{dbus::UnitState, firewall::Backend};

    #[test]
    fn starts_on_first_panel() {
        assert_eq!(App::new().selected(), Panel::Bluetooth);
    }

    #[test]
    fn next_advances_and_wraps() {
        let mut app = App::new();
        app.next();
        assert_eq!(app.selected(), Panel::Wifi);
        for _ in 0..5 {
            app.next();
        }
        assert_eq!(app.selected(), Panel::Bluetooth);
    }

    #[test]
    fn prev_wraps_to_last() {
        let mut app = App::new();
        app.prev();
        assert_eq!(app.selected(), Panel::Firewall);
        app.prev();
        assert_eq!(app.selected(), Panel::Audio);
    }

    #[test]
    fn quit_keys_set_the_flag() {
        for code in [KeyCode::Char('q'), KeyCode::Esc] {
            let mut app = App::new();
            app.handle_key(code);
            assert!(app.should_quit, "{code:?}");
        }
    }

    #[test]
    fn down_keys_select_next_panel() {
        for code in [KeyCode::Down, KeyCode::Char('j')] {
            let mut app = App::new();
            app.handle_key(code);
            assert_eq!(app.selected(), Panel::Wifi, "{code:?}");
        }
    }

    #[test]
    fn up_keys_select_previous_panel() {
        for code in [KeyCode::Up, KeyCode::Char('k')] {
            let mut app = App::new();
            app.handle_key(code);
            assert_eq!(app.selected(), Panel::Firewall, "{code:?}");
        }
    }

    #[test]
    fn other_keys_change_nothing() {
        let mut app = App::new();
        app.handle_key(KeyCode::Char('x'));
        assert_eq!(app.selected(), Panel::Bluetooth);
        assert!(!app.should_quit);
    }

    #[test]
    fn firewall_starts_loading() {
        assert_eq!(App::new().firewall, Load::Loading);
    }

    #[test]
    fn firewall_result_becomes_ready() {
        let status = FirewallStatus {
            services: vec![(Backend::Firewalld, UnitState::Active)],
        };
        let mut app = App::new();
        app.apply(Msg::Firewall(Ok(status.clone())));
        assert_eq!(app.firewall, Load::Ready(status));
    }

    #[test]
    fn firewall_error_becomes_failed() {
        let mut app = App::new();
        app.apply(Msg::Firewall(Err("boom".into())));
        assert_eq!(app.firewall, Load::Failed("boom".into()));
    }

    #[test]
    fn quit_sets_flag() {
        let mut app = App::new();
        assert!(!app.should_quit);
        app.quit();
        assert!(app.should_quit);
    }
}
