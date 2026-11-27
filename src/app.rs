use crate::panel::Panel;

#[derive(Debug, Default)]
pub struct App {
    selected: usize,
    pub should_quit: bool,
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn quit_sets_flag() {
        let mut app = App::new();
        assert!(!app.should_quit);
        app.quit();
        assert!(app.should_quit);
    }
}
