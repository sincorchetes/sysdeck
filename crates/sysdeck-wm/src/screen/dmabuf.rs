//! `linux-dmabuf`: programs hand over what they drew on the graphics card without a copy.
//!
//! A buffer is accepted only after the renderer has taken it. The renderer belongs to the
//! screen and the requests arrive at the state, so they wait there until the screen is next.

use std::fs;
use std::mem;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::ImportDma;
use smithay::wayland::dmabuf::{
    DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
};

use super::Screen;
use crate::state::State;

/// The most buffers that can wait to be taken. A turn of the event loop empties the list.
const WAITING: usize = 64;

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        buffer: Dmabuf,
        notifier: ImportNotifier,
    ) {
        if self.imports.len() >= WAITING {
            notifier.failed();
            return;
        }
        self.imports.push((buffer, notifier));
    }
}

impl Screen {
    /// Announces the protocol with the formats of the card that draws the screen. Without a
    /// device to name, programs are told the formats alone (version 3).
    pub(super) fn offer_dmabuf(&mut self, state: &mut State) {
        let formats = self.backend.renderer().dmabuf_formats();
        let device = self.render_node().and_then(|path| fs::metadata(path).ok());
        let feedback = device.and_then(|node| {
            DmabufFeedbackBuilder::new(node.rdev(), formats.clone())
                .build()
                .ok()
        });
        match feedback {
            Some(feedback) => {
                state
                    .dmabuf
                    .create_global_with_default_feedback::<State>(&state.display, &feedback);
            }
            None => {
                eprintln!("sysdeck-wm: no render device found: linux-dmabuf without feedback");
                state.dmabuf.create_global::<State>(&state.display, formats);
            }
        }
    }

    /// The render device of the card that draws the screen.
    pub(super) fn render_node(&mut self) -> Option<PathBuf> {
        let display = self.backend.renderer().egl_context().display();
        let device = EGLDevice::device_for_display(display).ok()?;
        device.render_device_path().ok()
    }

    pub fn take_buffers(&mut self, state: &mut State) {
        for (buffer, notifier) in mem::take(&mut state.imports) {
            match self.backend.renderer().import_dmabuf(&buffer, None) {
                Ok(_) => {
                    // The error means the program is gone: there is nobody to tell.
                    let _ = notifier.successful::<State>();
                }
                Err(error) => {
                    eprintln!("sysdeck-wm: a buffer of a program was refused: {error}");
                    notifier.failed();
                }
            }
        }
    }
}
