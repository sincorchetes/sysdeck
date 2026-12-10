//! The mouse over the window: reports for the program, and zooming with the wheel.

use crossterm::event::KeyModifiers;
use sysdeck_terminal::host::{Mouse, mouse_report};
use winit::{
    dpi::PhysicalPosition,
    event::{ElementState, MouseButton, MouseScrollDelta},
};

use super::Running;

impl Running {
    fn mouse(&mut self, event: Mouse) {
        let view = self.screen.screen();
        let report = mouse_report(
            event,
            KeyModifiers::NONE,
            self.pointer,
            view.mouse_protocol_mode(),
            view.mouse_protocol_encoding(),
        );
        if let Some(bytes) = report {
            self.send(&bytes);
        }
    }

    pub(super) fn moved(&mut self, position: PhysicalPosition<f64>) {
        let cell = self.surface.cell();
        let (rows, cols) = self.screen.screen().size();
        let index = |pixels: f64, each: f32, last: u16| {
            ((pixels.max(0.0) / f64::from(each)) as u16).min(last.saturating_sub(1))
        };
        let pointer = (
            index(position.y, cell.height, rows.get()),
            index(position.x, cell.width, cols.get()),
        );
        if pointer != self.pointer {
            self.pointer = pointer;
            if let Some(button) = self.held {
                self.mouse(Mouse::Drag(button));
            }
        }
    }

    pub(super) fn button(&mut self, button: MouseButton, state: ElementState) {
        let number = match button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            _ => return,
        };
        if state == ElementState::Pressed {
            self.held = Some(number);
            self.mouse(Mouse::Press(number));
        } else {
            self.held = None;
            self.mouse(Mouse::Release(number));
        }
    }

    /// `Ctrl` and the wheel zoom; the wheel alone belongs to the program.
    pub(super) fn scrolled(&mut self, delta: MouseScrollDelta) {
        if self.modifiers.control_key() {
            if let Some(zoom) = self.wheel.turn(delta) {
                self.zoom(zoom);
            }
            return;
        }
        let up = match delta {
            MouseScrollDelta::LineDelta(_, y) => y,
            MouseScrollDelta::PixelDelta(p) => p.y as f32,
        };
        if up != 0.0 {
            let wheel = if up > 0.0 {
                Mouse::WheelUp
            } else {
                Mouse::WheelDown
            };
            self.mouse(wheel);
        }
    }
}
