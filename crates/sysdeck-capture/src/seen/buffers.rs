//! What the compositor says of the buffers of the card. Nothing: the buffer is made with
//! `create_immed`, so no answer is waited for, and the capturer asks for no feedback (the card
//! comes from the session of capture) nor looks at when a buffer is released.

use sysdeck_client_toolkit::delegate_dmabuf;
use sysdeck_client_toolkit::dmabuf::{DmabufFeedback, DmabufHandler, DmabufState};
use sysdeck_client_toolkit::reexports::client::protocol::wl_buffer::WlBuffer;
use sysdeck_client_toolkit::reexports::client::{Connection, QueueHandle};
use sysdeck_client_toolkit::reexports::protocols::wp::linux_dmabuf::zv1::client::{
    zwp_linux_buffer_params_v1::ZwpLinuxBufferParamsV1,
    zwp_linux_dmabuf_feedback_v1::ZwpLinuxDmabufFeedbackV1,
};

use super::Seen;

impl DmabufHandler for Seen {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_feedback(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &ZwpLinuxDmabufFeedbackV1,
        _: DmabufFeedback,
    ) {
    }

    fn created(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &ZwpLinuxBufferParamsV1,
        _: WlBuffer,
    ) {
    }

    fn failed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &ZwpLinuxBufferParamsV1) {}

    fn released(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlBuffer) {}
}

delegate_dmabuf!(Seen);
