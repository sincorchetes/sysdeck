//! The mouse: a click selects, a second one goes in, the columns beside this one lead
//! there, and the wheel moves the cursor.

use std::time::{Duration, Instant};

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::{Areas, FilesPanel};

/// Entries the cursor moves for a notch of the wheel.
const WHEEL: isize = 3;
/// The longest wait between two clicks on the same entry for them to be a double one.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl FilesPanel {
    pub(super) fn mouse(&mut self, event: MouseEvent) {
        self.notice = None;
        match event.kind {
            MouseEventKind::ScrollDown => self.step(WHEEL),
            MouseEventKind::ScrollUp => self.step(-WHEEL),
            MouseEventKind::Down(MouseButton::Left) => {
                self.click(Position::new(event.column, event.row));
            }
            _ => {}
        }
    }

    fn click(&mut self, at: Position) {
        let Areas { above, here, there } = self.areas;
        if here.contains(at) {
            self.click_entry(usize::from(at.y - here.y));
        } else if above.contains(at) {
            self.click_above(usize::from(at.y - above.y));
        } else if there.contains(at) {
            self.down();
        }
    }

    /// A click on a line of this folder: the cursor goes there, and a second click in quick
    /// succession goes in.
    fn click_entry(&mut self, row: usize) {
        let index = self.scroll.offset() + row;
        let Some(name) = self.visible().get(index).map(|e| e.name.clone()) else {
            return;
        };
        let again = self
            .last_click
            .take()
            .is_some_and(|(last, when)| last == name && when.elapsed() < DOUBLE_CLICK);
        self.select(name.clone());
        if again {
            self.down();
        } else {
            self.last_click = Some((name, Instant::now()));
        }
    }

    /// A click on a line of the folder above: if it is a folder other than this one, go there.
    fn click_above(&mut self, row: usize) {
        let Some(parent) = self.folder.parent() else {
            return;
        };
        let rows = usize::from(self.areas.above.height);
        let (skip, shown) = self.above_view(rows);
        let Some(entry) = shown.get(skip + row).filter(|e| e.is_folder()) else {
            return;
        };
        let folder = parent.join(&entry.name);
        if folder != self.folder {
            self.enter(folder);
        }
    }
}
