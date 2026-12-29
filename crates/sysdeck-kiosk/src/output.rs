//! Which connector, which CRTC and which mode the scanout uses.

use std::io;

use drm::control::{Device as ControlDevice, Mode, ResourceHandles, connector, crtc};

pub struct Output {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub mode: Mode,
}

/// The first connected connector, with its first mode (the preferred one) and a CRTC for it.
pub fn find<D: ControlDevice>(card: &D) -> io::Result<Output> {
    let resources = card.resource_handles()?;
    for &handle in resources.connectors() {
        let info = card.get_connector(handle, true)?;
        if info.state() != connector::State::Connected {
            continue;
        }
        let Some(&mode) = info.modes().first() else {
            continue;
        };
        let crtc = pick_crtc(card, &resources, &info)?;
        return Ok(Output {
            connector: handle,
            crtc,
            mode,
        });
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no connected output",
    ))
}

fn pick_crtc<D: ControlDevice>(
    card: &D,
    resources: &ResourceHandles,
    info: &connector::Info,
) -> io::Result<crtc::Handle> {
    if let Some(encoder) = info.current_encoder()
        && let Some(crtc) = card.get_encoder(encoder)?.crtc()
    {
        return Ok(crtc);
    }
    for &encoder in info.encoders() {
        let encoder = card.get_encoder(encoder)?;
        if let Some(&crtc) = resources.filter_crtcs(encoder.possible_crtcs()).first() {
            return Ok(crtc);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no CRTC for the connector",
    ))
}
