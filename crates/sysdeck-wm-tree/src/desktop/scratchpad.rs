//! The scratchpad, as in i3: windows put away out of every workspace, brought back floating on
//! the workspace shown, and put away again.

use super::Desktop;
use crate::{Rect, WindowId};

/// A window of the scratchpad.
#[derive(Clone, Copy, Debug)]
pub struct Scratch {
    pub window: WindowId,
    /// Where it floated the last time, with its title bar; none if it never did.
    area: Option<Rect>,
    /// Whether it is put away: in no workspace.
    hidden: bool,
}

/// What asking for the scratchpad did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scratched {
    /// The window that had the focus was put away.
    Hidden(WindowId),
    /// A window was brought to the workspace shown, floating, with the focus.
    Shown(WindowId),
}

impl Desktop {
    /// Puts away the focused window of the workspace shown. `None` if there is none.
    pub fn to_scratchpad(&mut self) -> Option<WindowId> {
        let window = self.focused()?;
        self.put_away(window).then_some(window)
    }

    /// The window of the scratchpad with the focus is put away; otherwise the first one that is
    /// put away comes to the workspace shown, floating at where it was or else at `area`.
    pub fn scratchpad(&mut self, area: Rect) -> Option<Scratched> {
        if let Some(window) = self.focused().filter(|window| self.is_scratch(*window))
            && self.put_away(window)
        {
            return Some(Scratched::Hidden(window));
        }
        let at = self.scratch.iter().position(|scratch| scratch.hidden)?;
        let scratch = self.scratch.get_mut(at)?;
        scratch.hidden = false;
        let (window, floated) = (scratch.window, scratch.area.unwrap_or(area));
        self.shown_mut()?.add_floating(window, floated);
        Some(Scratched::Shown(window))
    }

    /// Whether a window is one of the scratchpad, put away or not.
    pub fn is_scratch(&self, window: WindowId) -> bool {
        self.scratch.iter().any(|scratch| scratch.window == window)
    }

    /// Whether a window is put away.
    pub fn is_put_away(&self, window: WindowId) -> bool {
        self.scratch
            .iter()
            .any(|scratch| scratch.hidden && scratch.window == window)
    }

    /// How many windows are put away.
    pub(super) fn put_away_count(&self) -> usize {
        self.scratch.iter().filter(|scratch| scratch.hidden).count()
    }

    /// Forgets a window of the scratchpad that is gone.
    pub(super) fn forget_scratch(&mut self, window: WindowId) -> bool {
        let before = self.scratch.len();
        self.scratch.retain(|scratch| scratch.window != window);
        self.scratch.len() != before
    }

    /// Takes a window of the workspace shown out of it, to the scratchpad.
    fn put_away(&mut self, window: WindowId) -> bool {
        let Some(removed) = self
            .shown_mut()
            .and_then(|workspace| workspace.remove(window))
        else {
            return false;
        };
        let floated = removed;
        match self
            .scratch
            .iter_mut()
            .find(|scratch| scratch.window == window)
        {
            Some(scratch) => {
                scratch.hidden = true;
                scratch.area = floated.or(scratch.area);
            }
            None => self.scratch.push(Scratch {
                window,
                area: floated,
                hidden: true,
            }),
        }
        true
    }
}
