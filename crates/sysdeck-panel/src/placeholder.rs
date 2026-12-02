use std::borrow::Cow;

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, style::Style, text::Line};
use rust_i18n::t;

use crate::{
    job::Job,
    palette,
    panel::{Focus, PanelView},
    scroll::Scroll,
};

/// A panel that is not implemented yet: its heading and a "not implemented" note.
///
/// The title is a function because the text must come from the owning crate's catalog.
pub struct Placeholder {
    id: &'static str,
    title: fn() -> Cow<'static, str>,
    icon: &'static str,
    scroll: Scroll,
}

impl Placeholder {
    pub fn new(id: &'static str, title: fn() -> Cow<'static, str>, icon: &'static str) -> Self {
        Self {
            id,
            title,
            icon,
            scroll: Scroll::default(),
        }
    }
}

impl PanelView for Placeholder {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> Cow<'static, str> {
        (self.title)()
    }

    fn icon(&self) -> &'static str {
        self.icon
    }

    fn handle_key(&mut self, code: KeyCode, focus: Focus) -> Vec<Job> {
        if focus == Focus::Work {
            self.scroll.handle_key(code);
        }
        vec![]
    }

    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let lines = vec![
            // Two spaces: wide Nerd Font glyphs overlap a single one.
            Line::from(format!("{}  {}", self.icon, self.title())),
            Line::from(""),
            Line::styled(
                t!("not_implemented").into_owned(),
                Style::new().fg(palette::muted()),
            ),
        ];
        self.scroll.show(frame, area, lines);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};
    use sysdeck_testutil::assert_same_keys;

    use super::*;

    fn demo() -> Placeholder {
        Placeholder::new("demo", || Cow::Borrowed("Demo"), "\u{f293}")
    }

    fn render(panel: &mut Placeholder, height: u16) -> String {
        let mut term = Terminal::new(TestBackend::new(40, height)).unwrap();
        term.draw(|f| panel.draw(f, f.area())).unwrap();
        term.backend().to_string()
    }

    #[test]
    fn it_reports_what_it_was_built_with() {
        let panel = demo();
        assert_eq!(panel.id(), "demo");
        assert_eq!(panel.title(), "Demo");
        assert_eq!(panel.icon(), "\u{f293}");
    }

    #[test]
    fn the_heading_leaves_room_for_wide_icons() {
        let out = render(&mut demo(), 5);
        assert!(out.contains("\u{f293}  Demo"), "{out}");
        assert!(out.contains("Not implemented yet."), "{out}");
    }

    #[test]
    fn it_scrolls_only_with_the_work_area_focused() {
        let mut panel = demo();
        panel.handle_key(KeyCode::Down, Focus::Sidebar);
        assert_eq!(panel.scroll.offset(), 0);
        panel.handle_key(KeyCode::Down, Focus::Work);
        assert_eq!(panel.scroll.offset(), 1);
    }

    #[test]
    fn a_short_viewport_scrolls_to_the_note() {
        let mut panel = demo();
        for _ in 0..5 {
            panel.handle_key(KeyCode::Down, Focus::Work);
        }
        let out = render(&mut panel, 1);
        assert!(out.contains("Not implemented yet."), "{out}");
        assert!(!out.contains("Demo"), "{out}");
    }

    #[test]
    fn the_catalogs_have_the_same_keys() {
        assert_same_keys(
            include_str!("../locales/en-US.yml"),
            include_str!("../locales/es-ES.yml"),
        );
    }

    #[test]
    fn the_default_help_is_translated() {
        for locale in ["en-US", "es-ES"] {
            assert!(!t!("help_work", locale = locale).contains("help_work"));
            assert!(!t!("not_implemented", locale = locale).contains("not_implemented"));
        }
    }
}
