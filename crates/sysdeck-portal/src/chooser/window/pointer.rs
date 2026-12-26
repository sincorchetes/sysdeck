//! The pointer over the window: the left button clicks a line of the list.

use sysdeck_wayland::delegate_pointer;
use sysdeck_wayland::seat::pointer::BTN_LEFT;
use sysdeck_wayland::seat::{PointerEvent, PointerEventKind, PointerHandler, Seat};

use super::Window;

impl PointerHandler for Window {
    fn pointer_frame(&mut self, _: &Seat, events: &[PointerEvent]) {
        for event in events {
            if let PointerEventKind::Press { button, .. } = event.kind
                && button == BTN_LEFT
            {
                self.click(event.position.1);
            }
        }
    }
}

delegate_pointer!(Window);
