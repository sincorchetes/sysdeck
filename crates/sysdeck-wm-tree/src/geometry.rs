//! Where each window and each title goes on a screen.

use crate::WindowId;
use crate::node::{Container, Node};
use crate::{Axis, Layout};

mod rect;

pub use rect::Rect;

/// A window that is seen, and where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub window: WindowId,
    pub area: Rect,
    pub focused: bool,
    pub floating: bool,
    /// Over the whole screen, with no title and no border.
    pub fullscreen: bool,
}

/// A title bar. A window beside others has its own; stacked and tabbed ones are listed together
/// above the one shown, and a tab that holds several windows is named after its focused one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Title {
    pub window: WindowId,
    pub area: Rect,
    /// Whether what it names has the keyboard.
    pub focused: bool,
    /// Whether what it names is the one its container shows or last had the focus in.
    pub chosen: bool,
    pub floating: bool,
}

/// What is seen of a workspace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scene {
    pub windows: Vec<Placement>,
    pub titles: Vec<Title>,
}

impl Container {
    /// Adds to `scene` what is seen inside `area`, with title bars `bar` high. `focused` says
    /// whether this container has the focus.
    pub fn place(&self, area: Rect, bar: u32, focused: bool, scene: &mut Scene) {
        match self.layout {
            Layout::SplitHorizontal | Layout::SplitVertical => {
                self.place_side_by_side(area, bar, focused, scene);
            }
            Layout::Tabbed => self.place_one_shown(Axis::Horizontal, area, bar, focused, scene),
            Layout::Stacking => self.place_one_shown(Axis::Vertical, area, bar, focused, scene),
        }
    }

    fn place_side_by_side(&self, area: Rect, bar: u32, focused: bool, scene: &mut Scene) {
        let count = self.child_count();
        for (index, child) in (0..count).zip(&self.children) {
            let chosen = usize::try_from(index) == Ok(self.focused);
            let focused = focused && chosen;
            let area = area.part(self.layout.axis(), index, count);
            match child {
                Node::Window(window) => {
                    let (title, body) = area.cut_top(bar);
                    scene.titles.push(Title {
                        window: *window,
                        area: title,
                        focused,
                        chosen,
                        floating: false,
                    });
                    scene.windows.push(Placement {
                        window: *window,
                        area: body,
                        floating: false,
                        focused,
                        fullscreen: false,
                    });
                }
                Node::Container(inner) => inner.place(area, bar, focused, scene),
            }
        }
    }

    /// Titles listed along `axis`, and under them the focused child alone.
    fn place_one_shown(&self, axis: Axis, area: Rect, bar: u32, focused: bool, scene: &mut Scene) {
        let count = self.child_count();
        let height = match axis {
            Axis::Horizontal => bar,
            Axis::Vertical => bar.saturating_mul(count),
        };
        let (titles, body) = area.cut_top(height);
        for (index, child) in (0..count).zip(&self.children) {
            let chosen = usize::try_from(index) == Ok(self.focused);
            let focused = focused && chosen;
            let name = match child {
                Node::Window(window) => Some(*window),
                Node::Container(inner) => inner.focused_window(),
            };
            if let Some(window) = name {
                scene.titles.push(Title {
                    window,
                    area: titles.part(axis, index, count),
                    focused,
                    chosen,
                    floating: false,
                });
            }
            match child {
                _ if !chosen => {}
                Node::Window(window) => scene.windows.push(Placement {
                    window: *window,
                    area: body,
                    floating: false,
                    focused,
                    fullscreen: false,
                }),
                Node::Container(inner) => inner.place(body, bar, focused, scene),
            }
        }
    }

    fn child_count(&self) -> u32 {
        u32::try_from(self.children.len()).unwrap_or(u32::MAX)
    }
}
