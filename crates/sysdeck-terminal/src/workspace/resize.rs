//! Resizing splits by dragging the border between them.

use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::Workspace;

impl Workspace {
    /// Says whether the event was about a divider: it went down on one, or it is moving
    /// the one it went down on.
    pub fn resize_mouse(&mut self, mouse: MouseEvent) -> bool {
        let at = Position::new(mouse.column, mouse.row);
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return false;
        };
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.resizing = tab.root.divider_at(self.area, at);
                self.resizing.is_some()
            }
            MouseEventKind::Drag(MouseButton::Left) => match &self.resizing {
                Some(path) => {
                    tab.root.move_divider(self.area, path, at);
                    true
                }
                None => false,
            },
            MouseEventKind::Up(MouseButton::Left) => self.resizing.take().is_some(),
            _ => false,
        }
    }
}
