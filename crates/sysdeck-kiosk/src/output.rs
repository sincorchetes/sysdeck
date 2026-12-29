//! Which connector, which CRTC and which mode the scanout uses.

use std::io;

use drm::control::{Device as ControlDevice, Mode, ResourceHandles, connector, crtc};

use crate::describe::output_line;
use crate::step::during;

pub struct Output {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub mode: Mode,
}

/// The first connected connector, with its first mode (the preferred one) and a CRTC for it.
pub fn find<D: ControlDevice>(card: &D) -> io::Result<Output> {
    let resources = card
        .resource_handles()
        .map_err(during("read the resources of the card"))?;
    for &handle in resources.connectors() {
        let info = card
            .get_connector(handle, true)
            .map_err(during("read a connector"))?;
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

/// One line for each connector of the card, with `*` on the one in use.
pub fn list<D: ControlDevice>(
    card: &D,
    used: Option<connector::Handle>,
) -> io::Result<Vec<String>> {
    let resources = card
        .resource_handles()
        .map_err(during("read the resources of the card"))?;
    let mut lines = Vec::new();
    for &handle in resources.connectors() {
        let info = card
            .get_connector(handle, false)
            .map_err(during("read a connector"))?;
        let name = format!("{:?}-{}", info.interface(), info.interface_id());
        let state = format!("{:?}", info.state()).to_lowercase();
        let mode = info
            .modes()
            .first()
            .map(|mode| (mode.size().0, mode.size().1, mode.vrefresh()));
        lines.push(output_line(&name, &state, mode, Some(handle) == used));
    }
    Ok(lines)
}

fn pick_crtc<D: ControlDevice>(
    card: &D,
    resources: &ResourceHandles,
    info: &connector::Info,
) -> io::Result<crtc::Handle> {
    if let Some(encoder) = info.current_encoder()
        && let Some(crtc) = card
            .get_encoder(encoder)
            .map_err(during("read an encoder"))?
            .crtc()
    {
        return Ok(crtc);
    }
    for &encoder in info.encoders() {
        let encoder = card
            .get_encoder(encoder)
            .map_err(during("read an encoder"))?;
        if let Some(&crtc) = resources.filter_crtcs(encoder.possible_crtcs()).first() {
            return Ok(crtc);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no CRTC for the connector",
    ))
}
