//! Where the last frame drew what the shell's own clicks are on: the module list and the work
//! area. What widgets say can be clicked (hints, rows of a form) comes through
//! [`sysdeck_panel::click`].

use ratatui::layout::Rect;
use sysdeck_panel::click::{self, Region};

#[derive(Debug, Default, Clone)]
pub struct Hits {
    /// What the frame said could be clicked, oldest first.
    pub regions: Vec<Region>,
    /// The module list, and how many of its first rows are scrolled out of view.
    pub sidebar: Rect,
    pub sidebar_offset: usize,
    /// The block of the selected panel.
    pub work: Rect,
    /// The clock at the bottom, which opens the calendar.
    pub clock: Rect,
    /// The calendar, while it is open.
    pub calendar: Rect,
}

fn contains(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x && column < area.right() && row >= area.y && row < area.bottom()
}

impl Hits {
    /// The keys a click here stands for.
    pub fn keys_at(&self, column: u16, row: u16) -> Option<&[crossterm::event::KeyCode]> {
        click::topmost(&self.regions, column, row).map(|region| region.keys.as_slice())
    }

    /// The module under the pointer: its position in the list of panels.
    pub fn module_at(&self, column: u16, row: u16) -> Option<usize> {
        let inner = Rect {
            x: self.sidebar.x + 1,
            y: self.sidebar.y + 1,
            width: self.sidebar.width.saturating_sub(2),
            height: self.sidebar.height.saturating_sub(2),
        };
        contains(inner, column, row).then(|| self.sidebar_offset + usize::from(row - inner.y))
    }

    pub fn in_work(&self, column: u16, row: u16) -> bool {
        contains(self.work, column, row)
    }

    pub fn on_clock(&self, column: u16, row: u16) -> bool {
        contains(self.clock, column, row)
    }

    pub fn in_calendar(&self, column: u16, row: u16) -> bool {
        contains(self.calendar, column, row)
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::KeyCode;

    use super::*;

    #[test]
    fn a_click_finds_the_keys_of_the_region_under_it() {
        let hits = Hits {
            regions: vec![Region {
                area: Rect::new(2, 9, 6, 1),
                keys: vec![KeyCode::Down, KeyCode::Right],
            }],
            ..Hits::default()
        };

        assert_eq!(
            hits.keys_at(2, 9),
            Some([KeyCode::Down, KeyCode::Right].as_slice())
        );
        assert_eq!(hits.keys_at(8, 9), None, "just past its end");
        assert_eq!(hits.keys_at(2, 8), None, "another row");
    }

    #[test]
    fn a_click_finds_the_module_under_it_counting_what_is_scrolled_away() {
        let hits = Hits {
            sidebar: Rect::new(0, 0, 21, 10),
            sidebar_offset: 4,
            ..Hits::default()
        };

        assert_eq!(hits.module_at(3, 1), Some(4), "the first visible row");
        assert_eq!(hits.module_at(3, 3), Some(6));
        assert_eq!(hits.module_at(3, 0), None, "the border");
        assert_eq!(hits.module_at(3, 9), None, "the border below");
        assert_eq!(hits.module_at(0, 3), None, "the border at the side");
        assert_eq!(hits.module_at(25, 3), None, "outside the list");
    }

    #[test]
    fn the_work_area_is_told_from_the_rest() {
        let hits = Hits {
            work: Rect::new(21, 0, 30, 10),
            ..Hits::default()
        };

        assert!(hits.in_work(21, 0));
        assert!(!hits.in_work(20, 0));
        assert!(!hits.in_work(51, 0));
    }
}
