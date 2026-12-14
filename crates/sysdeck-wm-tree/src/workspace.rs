//! One workspace: the tree of tiled windows and, above it, the floating ones.

use crate::node::Container;
use crate::{Direction, Placement, Rect, Refused, Scene, Title, WindowId};

/// How far a key moves a floating window.
const STEP: i32 = 10;

#[derive(Clone, Copy, Debug)]
pub struct Floating {
    pub window: WindowId,
    /// With its title bar. A width of zero: its size is not known yet.
    pub area: Rect,
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub tiled: Container,
    /// From the one below to the one on top.
    pub floating: Vec<Floating>,
    /// Whether the focus is among the floating windows: then the one on top has it.
    on_floating: bool,
    /// The window that is to fill the screen.
    pub fullscreen: Option<WindowId>,
}

impl Workspace {
    pub fn contains(&self, window: WindowId) -> bool {
        self.tiled.contains(window) || self.floating.iter().any(|f| f.window == window)
    }

    pub fn window_count(&self) -> usize {
        self.tiled
            .window_count()
            .saturating_add(self.floating.len())
    }

    pub fn floating_has_focus(&self) -> bool {
        !self.floating.is_empty() && (self.on_floating || self.tiled.focused_window().is_none())
    }

    pub fn focused_window(&self) -> Option<WindowId> {
        if self.floating_has_focus() {
            self.floating.last().map(|f| f.window)
        } else {
            self.tiled.focused_window()
        }
    }

    /// The window that fills the screen now: the one meant to, while it has the focus or a
    /// floating window over it does.
    pub fn filling(&self) -> Option<WindowId> {
        self.fullscreen.filter(|window| {
            self.floating_has_focus() || self.tiled.focused_window() == Some(*window)
        })
    }

    pub fn add_tiled(&mut self, window: WindowId) {
        self.tiled.add_beside_focus(window);
        self.on_floating = false;
    }

    pub fn add_floating(&mut self, window: WindowId, area: Rect) {
        self.floating.push(Floating { window, area });
        self.on_floating = true;
    }

    /// Takes a window out: `Some` with where it floated, `Some(None)` if it was tiled and
    /// `None` if it is not here.
    pub fn remove(&mut self, window: WindowId) -> Option<Option<Rect>> {
        if self.fullscreen == Some(window) {
            self.fullscreen = None;
        }
        if let Some(index) = self.floating.iter().position(|f| f.window == window) {
            return Some(Some(self.floating.remove(index).area));
        }
        let removed = self.tiled.remove_window(window);
        self.tiled.prune();
        removed.then_some(None)
    }

    /// A floating window that gets the focus goes on top.
    pub fn focus_window(&mut self, window: WindowId) -> bool {
        if let Some(index) = self.floating.iter().position(|f| f.window == window) {
            let raised = self.floating.remove(index);
            self.floating.push(raised);
            self.on_floating = true;
            return true;
        }
        let found = self.tiled.focus_window(window);
        if found {
            self.on_floating = false;
        }
        found
    }

    /// Between the tiled windows and the floating ones.
    pub fn toggle_focus(&mut self) {
        self.on_floating = !self.floating_has_focus();
    }

    /// Among floating windows, right and down bring up the one at the bottom, and left and up
    /// send the top one there.
    pub fn focus_towards(&mut self, direction: Direction) -> bool {
        if !self.floating_has_focus() {
            return self.tiled.focus_towards(direction);
        }
        if self.floating.len() < 2 {
            return false;
        }
        if direction.is_backwards() {
            self.floating.rotate_right(1);
        } else {
            self.floating.rotate_left(1);
        }
        true
    }

    pub fn move_towards(&mut self, direction: Direction) -> Result<bool, Refused> {
        if !self.floating_has_focus() {
            return self.tiled.move_towards(direction);
        }
        if let Some(top) = self.floating.last_mut() {
            top.area = top.area.stepped(direction, STEP);
        }
        Ok(true)
    }

    /// The focused window leaves the tree to float at `area`, or goes back into it.
    pub fn toggle_floating(&mut self, area: Rect) {
        let floats = self.floating_has_focus();
        let Some(window) = self.focused_window() else {
            return;
        };
        self.remove(window);
        if floats {
            self.add_tiled(window);
        } else {
            self.add_floating(window, area);
        }
    }
}

impl Workspace {
    /// What is seen of it on a screen of this area, with title bars `bar` high. The floating
    /// windows come last, each over the one before.
    /// `keyboard`: whether its screen has it, so one of its windows is the focused one.
    pub fn place(&self, area: Rect, bar: u32, keyboard: bool, scene: &mut Scene) {
        let on_floating = self.floating_has_focus();
        self.tiled.place(area, bar, keyboard && !on_floating, scene);
        for (index, floating) in self.floating.iter().enumerate() {
            let top = Some(index) == self.floating.len().checked_sub(1);
            let focused = keyboard && on_floating && top;
            let (title, body) = floating.area.cut_top(bar);
            if floating.area.width > 0 {
                scene.titles.push(Title {
                    window: floating.window,
                    area: title,
                    focused,
                    chosen: focused,
                    floating: true,
                });
            }
            scene.windows.push(Placement {
                window: floating.window,
                area: body,
                focused,
                fullscreen: false,
                floating: true,
            });
        }
    }
}
