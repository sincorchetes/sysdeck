//! The pointer over the window: the left button clicks a line of the list.

use smithay_client_toolkit::delegate_pointer;
use smithay_client_toolkit::reexports::client::protocol::wl_pointer;
use smithay_client_toolkit::reexports::client::{Connection, QueueHandle};
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler,
};

use super::Window;

impl PointerHandler for Window {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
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
