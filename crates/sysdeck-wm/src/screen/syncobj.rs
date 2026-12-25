//! Announces explicit sync for the card that draws the screen.

use std::fs::OpenOptions;
use std::os::fd::OwnedFd;

use sysdeck_compositor::backend::drm::DrmDeviceFd;
use sysdeck_compositor::backend::renderer::gles::GlesRenderer;
use sysdeck_compositor::utils::DeviceFd;
use sysdeck_compositor::wayland::drm_syncobj::{DrmSyncobjState, supports_syncobj_eventfd};

use super::dmabuf::render_node;
use crate::state::State;

pub fn offer(renderer: &GlesRenderer, state: &mut State) {
    let node = render_node(renderer)
        .and_then(|path| OpenOptions::new().read(true).write(true).open(path).ok());
    let device = node.map(|file| DrmDeviceFd::new(DeviceFd::from(OwnedFd::from(file))));
    match device.filter(supports_syncobj_eventfd) {
        Some(device) => {
            state.sync.protocol = Some(DrmSyncobjState::new::<State>(&state.display, device));
        }
        None => eprintln!("sysdeck-wm: this card cannot do explicit sync"),
    }
}
