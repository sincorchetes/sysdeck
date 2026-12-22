//! The screens that are connected, side by side from left to right in the order they came, each
//! with the number the tree of windows knows it by.

use smithay::backend::input::InputTime;
use smithay::desktop::layer_map_for_output;
use smithay::output::Output;
use smithay::utils::{Logical, Point};
use sysdeck_monitors::{Placed, is_built_in, mirrors, place};
use sysdeck_wm_tree::{Direction, OutputId, Rect, Refused, WindowId};

use crate::neighbor::neighbor;
use crate::state::State;

/// How large things are on a screen, as a percentage.
pub fn percent_of(output: &Output) -> u16 {
    // A conversion from a float saturates.
    (output.current_scale().fractional_scale() * 100.0).round() as u16
}

/// The size in pixels of what a screen shows: its mode, turned as the screen is.
pub fn pixels_of(output: &Output) -> Option<(i32, i32)> {
    let mode = output.current_mode()?;
    let size = output.current_transform().transform_size(mode.size);
    Some((size.w, size.h))
}

/// The number of a screen, if it was added.
pub fn id_of(output: &Output) -> Option<OutputId> {
    output.user_data().get::<OutputId>().copied()
}

impl State {
    /// A screen was connected: it goes to the right of the others. False if there are too many.
    pub fn add_screen(&mut self, output: &Output) -> bool {
        self.last_output = self.last_output.saturating_add(1);
        let id = OutputId(self.last_output);
        if self.space.outputs().next().is_none() {
            // The first one takes the place of the screen the tree had.
            self.desktop
                .rename_output(self.desktop.focused_output(), id);
        } else if !self.desktop.add_output(id) {
            return false;
        }
        output.user_data().insert_if_missing_threadsafe(|| id);
        self.space.map_output(output, (0, 0));
        self.place_homes();
        self.screens_changed();
        true
    }

    /// A screen was unplugged. Its windows stay in their workspace, which is no longer shown.
    pub fn remove_screen(&mut self, output: &Output) {
        for layer in layer_map_for_output(output).layers() {
            layer.layer_surface().send_close();
        }
        output.leave_all();
        self.space.unmap_output(output);
        if let Some(id) = id_of(output) {
            self.desktop.remove_output(id);
            self.lock.forget(id);
        }
        self.screens_changed();
        self.keep_pointer_on_screens();
    }

    /// A screen the user turned off. What it showed goes where they are looking, if they were
    /// looking at it: sysdeck, to confirm the change, may be there.
    pub fn turn_off_screen(&mut self, output: &Output) {
        let focused = self.desktop.focused_output();
        let shown = id_of(output)
            .filter(|id| *id == focused)
            .and_then(|id| self.desktop.shown_on(id));
        self.remove_screen(output);
        if let Some(number) = shown {
            self.desktop.show(number);
            self.arrange();
        }
    }

    /// Places the screens beside each other and everything on them again. The one built into
    /// the computer is the first, and so the one a TV goes to the right of.
    pub fn screens_changed(&mut self) {
        let mut outputs: Vec<Output> = self.space.outputs().cloned().collect();
        outputs.sort_by_key(|output| !is_built_in(&output.name()));
        let sizes: Vec<_> = outputs
            .iter()
            .map(|output| {
                let area = self.area_of(output).unwrap_or_default();
                let side = self.wishes.of(&output.name()).side;
                (area.width, area.height, side)
            })
            .collect();
        let placed = place(&sizes);
        for (output, Placed { x, y }) in outputs.iter().zip(&placed) {
            output.change_current_state(None, None, None, Some((*x, *y).into()));
            self.space.map_output(output, (*x, *y));
            layer_map_for_output(output).arrange();
        }
        self.mirror_screens(&outputs, mirrors(&sizes));
        self.refresh_color_support();
        self.arrange();
        self.size_lock_surfaces();
        if self.lock.is_locked() {
            self.focus_lock_surface();
        }
    }

    /// Tells the tree which screens show what another shows.
    fn mirror_screens(&mut self, outputs: &[Output], sources: Vec<Option<usize>>) {
        for (output, source) in outputs.iter().zip(sources) {
            let source = source.and_then(|at| outputs.get(at)).and_then(id_of);
            if let Some(id) = id_of(output) {
                self.desktop.set_mirror(id, source);
            }
        }
    }

    /// The screen that lies that way from the one with the keyboard. A mirror is no place of its
    /// own, so it is not one.
    fn screen_towards(&self, direction: Direction) -> Option<OutputId> {
        let seen = |id: &OutputId| self.desktop.source_of(*id) == *id;
        let screens: Vec<_> = self
            .screen_ids()
            .into_iter()
            .filter(seen)
            .filter_map(|id| Some((id, self.area_of(self.output(id)?)?)))
            .collect();
        neighbor(&screens, self.desktop.focused_output(), direction)
    }

    /// An arrow went past the edge of what a screen shows: the keyboard goes to the screen that
    /// lies that way, and the pointer with it. False if there is none.
    pub fn focus_screen_towards(&mut self, direction: Direction) -> bool {
        let moved = self
            .screen_towards(direction)
            .is_some_and(|next| self.desktop.focus_output(next));
        if moved {
            self.point_at_the_middle();
        }
        moved
    }

    /// Moves the focused window that way; at the edge of what its screen shows, to the screen
    /// that lies there, and the keyboard follows it.
    pub fn move_towards(&mut self, direction: Direction) -> Result<(), Refused> {
        if self.desktop.move_window(direction)? {
            return Ok(());
        }
        if let Some(next) = self.screen_towards(direction) {
            self.desktop.send_to_output(next);
            self.desktop.focus_output(next);
            self.point_at_the_middle();
        }
        Ok(())
    }

    pub fn screen_ids(&self) -> Vec<OutputId> {
        self.space.outputs().filter_map(id_of).collect()
    }

    pub fn output(&self, id: OutputId) -> Option<&Output> {
        self.space
            .outputs()
            .find(|output| id_of(output) == Some(id))
    }

    /// The screen a mirror shows, if this is one.
    pub fn mirror_source(&self, output: &Output) -> Option<Output> {
        let id = id_of(output)?;
        let source = self.desktop.source_of(id);
        self.output(source).filter(|_| source != id).cloned()
    }

    /// The screen with the keyboard.
    pub fn current_output(&self) -> Option<&Output> {
        self.output(self.desktop.focused_output())
    }

    /// The screen a window is seen on; the one with the keyboard for one that is not seen.
    pub fn output_of_window(&self, window: WindowId) -> Option<&Output> {
        let seen = self.desktop.output_of(window);
        seen.and_then(|id| self.output(id))
            .or_else(|| self.current_output())
    }

    pub fn output_at(&self, point: Point<f64, Logical>) -> Option<&Output> {
        self.space.output_under(point).next()
    }

    pub fn area_of(&self, output: &Output) -> Option<Rect> {
        let area = self.space.output_geometry(output)?;
        Some(Rect {
            x: area.loc.x,
            y: area.loc.y,
            width: u32::try_from(area.size.w).ok()?,
            height: u32::try_from(area.size.h).ok()?,
        })
    }

    /// The area of the screen with the keyboard.
    pub fn screen_area(&self) -> Option<Rect> {
        self.area_of(self.current_output()?)
    }

    /// The nearest point to this one that is on a screen.
    pub fn on_screens(&self, point: Point<f64, Logical>) -> Option<Point<f64, Logical>> {
        let areas: Vec<Rect> = self
            .space
            .outputs()
            .filter_map(|output| self.area_of(output))
            .collect();
        nearest(&areas, point)
    }

    /// The pointer crossed to another screen: the keyboard goes with it.
    pub fn follow_pointer(&mut self, from: Point<f64, Logical>, to: Point<f64, Logical>) {
        let before = self.output_at(from).and_then(id_of);
        let Some(now) = self.output_at(to).and_then(id_of) else {
            return;
        };
        if before != Some(now) {
            self.focus_screen_at(to);
        }
    }

    /// Gives the keyboard to the screen under a point, if it did not have it.
    pub fn focus_screen_at(&mut self, at: Point<f64, Logical>) {
        let Some(there) = self.output_at(at).and_then(id_of) else {
            return;
        };
        let there = self.desktop.source_of(there);
        let held = self.drag.is_some() || self.menu.as_ref().is_some_and(|m| !m.has_ended());
        if held || self.lock.is_locked() || there == self.desktop.focused_output() {
            return;
        }
        if self.desktop.focus_output(there) {
            self.give_focus();
            self.needs_redraw = true;
        }
    }

    /// Puts the pointer in the middle of the screen with the keyboard.
    pub fn point_at_the_middle(&mut self) {
        let Some(area) = self.screen_area() else {
            return;
        };
        let middle = |start: i32, side: u32| f64::from(start) + f64::from(side) / 2.0;
        let at = (middle(area.x, area.width), middle(area.y, area.height));
        self.point_at(at.into(), InputTime::now());
    }

    fn keep_pointer_on_screens(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        if self.output_at(pointer.current_location()).is_none() {
            self.point_at_the_middle();
        }
    }
}

/// The nearest point inside any of the areas; their last pixel, not the one after it.
fn nearest(areas: &[Rect], point: Point<f64, Logical>) -> Option<Point<f64, Logical>> {
    let within = |value: f64, start: i32, side: u32| {
        let first = f64::from(start);
        value.clamp(first, first + f64::from(side.saturating_sub(1)))
    };
    let distance = |to: &Point<f64, Logical>| (to.x - point.x).powi(2) + (to.y - point.y).powi(2);
    areas
        .iter()
        .map(|area| {
            Point::from((
                within(point.x, area.x, area.width),
                within(point.y, area.y, area.height),
            ))
        })
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

#[cfg(test)]
mod tests;
