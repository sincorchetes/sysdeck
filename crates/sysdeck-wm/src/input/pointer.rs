//! What the pointer does: moving, buttons and the wheel, and the focus they give.

use super::*;

impl State {
    /// A pointer that says where it is, as the host's does: over all the screens together.
    pub(super) fn motion<B: InputBackend>(&mut self, event: &B::PointerMotionAbsoluteEvent) {
        let areas = self.space.outputs();
        let areas = areas.filter_map(|output| self.space.output_geometry(output));
        let Some(all) = areas.reduce(Rectangle::merge) else {
            return;
        };
        // Places on screens, in logical pixels: this sum cannot overflow.
        #[allow(clippy::arithmetic_side_effects)]
        let location = event.position_transformed(all.size) + all.loc.to_f64();
        if let Some(location) = self.on_screens(location) {
            self.point_at(location, event.time());
        }
    }

    /// A mouse or a touchpad, which say how far they went.
    pub(super) fn moved<B: InputBackend>(&mut self, event: &B::PointerMotionEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let (from, by) = (pointer.current_location(), event.delta());
        let Some(location) = self.on_screens((from.x + by.x, from.y + by.y).into()) else {
            return;
        };
        let moved = self.moved_by(location, by, event.delta_unaccel(), event.time());
        if let Some(location) = moved {
            self.point_at(location, event.time());
        }
    }

    pub fn point_at(&mut self, location: Point<f64, Logical>, time: InputTime) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.needs_redraw |= self.bare;
        self.follow_pointer(pointer.current_location(), location);
        // While a window is held, no client has the pointer.
        let under = match self.drag {
            Some(_) => None,
            None => self.hit(location).pointed(),
        };
        let motion = MotionEvent {
            location,
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, under, &motion);
        pointer.frame(self);
        self.activate_constraint();
        self.drag_to(location);
        self.show_edge_cursor(location);
        self.carry_dragged(location);
        self.focus_follows(location);
    }

    pub(super) fn button<B: InputBackend>(&mut self, event: &B::PointerButtonEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // The buttons of a held window are ours until the one that holds it is let go.
        if let Some(drag) = &self.drag {
            if event.state() == ButtonState::Released && event.button_code() == drag.button {
                self.end_drag();
            }
            return;
        }
        if event.state() == ButtonState::Pressed
            && !pointer.is_grabbed()
            && self.press(event.button_code(), pointer.current_location())
        {
            return;
        }
        let button = ButtonEvent {
            button: event.button_code(),
            state: event.state(),
            serial: SERIAL_COUNTER.next_serial(),
            time: event.time(),
        };
        pointer.button(self, &button);
        pointer.frame(self);
    }

    /// Gives the focus to what is pressed or touched: the window, or the screen if it is the bar
    /// or the background.
    pub fn focus_hit(&mut self, window: Option<WindowId>, at: Point<f64, Logical>) {
        let Some(id) = window else {
            // On the bar or the background of another screen: the keyboard goes there.
            self.focus_screen_at(at);
            return;
        };
        if self.desktop.focused() != Some(id) && self.desktop.focus_window(id) {
            self.arrange();
        }
    }

    /// Gives the focus to what is clicked. True if the press took hold of a floating window
    /// and is not for the client.
    pub(super) fn press(&mut self, button: u32, at: Point<f64, Logical>) -> bool {
        if button == LEFT && self.start_edge_drag(button, at) {
            return true;
        }
        let hit = self.hit(at);
        let Some(id) = hit.window else {
            self.focus_hit(None, at);
            return false;
        };
        self.focus_hit(Some(id), at);
        // What fills the screen is not moved nor resized.
        if self.desktop.fullscreen() == Some(id) {
            return false;
        }
        let main = self
            .seat
            .get_keyboard()
            .is_some_and(|keyboard| self.as_shortcut(&keyboard.modifier_state()).alt);
        let kind = match button {
            LEFT if main || hit.on_title => DragKind::Move,
            RIGHT if main => DragKind::Resize,
            _ => return false,
        };
        // A tiled window has no area of its own to resize: its edges are moved instead.
        self.start_drag(id, kind, button, at)
            || (kind == DragKind::Resize && self.start_tile_drag(id, button, at))
    }

    pub(super) fn scroll<B: InputBackend>(&mut self, event: &B::PointerAxisEvent) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let mut frame = AxisFrame::new(event.time()).source(event.source());
        for axis in [Axis::Horizontal, Axis::Vertical] {
            let steps = event.amount_v120(axis);
            // A wheel gives steps of 120; 15 logical pixels each is the usual.
            let amount = event
                .amount(axis)
                .unwrap_or_else(|| steps.unwrap_or(0.0) / 8.0);
            if amount != 0.0 {
                frame = frame.value(axis, amount);
                if let Some(steps) = steps {
                    frame = frame.v120(axis, steps as i32);
                }
            } else if event.amount(axis) == Some(0.0) {
                frame = frame.stop(axis);
            }
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }
}
