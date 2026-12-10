//! Announces explicit sync for the card that draws the screen.

use std::fs::OpenOptions;
use std::os::fd::OwnedFd;

use smithay::backend::drm::DrmDeviceFd;
use smithay::utils::DeviceFd;
use smithay::wayland::drm_syncobj::{DrmSyncobjState, supports_syncobj_eventfd};

use super::Screen;
use crate::state::State;

impl Screen {
    pub(super) fn offer_syncobj(&mut self, state: &mut State) {
        let node = self
            .render_node()
            .and_then(|path| OpenOptions::new().read(true).write(true).open(path).ok());
        let device = node.map(|file| DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file))));
        match device.filter(supports_syncobj_eventfd) {
            Some(device) => {
                state.sync.protocol = Some(DrmSyncobjState::new::<State>(&state.display, device));
            }
            None => eprintln!("sysdeck-wm: this card cannot do explicit sync"),
        }
    }
}
