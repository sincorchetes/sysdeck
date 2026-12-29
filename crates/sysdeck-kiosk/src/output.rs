//! Which connectors, which CRTCs and which modes the scanouts use.

use std::io;

use drm::control::{Device as ControlDevice, Mode, ResourceHandles, connector, crtc};

use crate::describe::output_line;
use crate::step::during;

pub struct Output {
    pub connector: connector::Handle,
    pub crtc: crtc::Handle,
    pub mode: Mode,
    /// What the connector is called (`HDMI-A-1`), to say which one a line is about.
    pub name: String,
}

impl Output {
    /// What says that an output is the same one as before: the connector and its mode.
    pub fn key(&self) -> Key {
        (
            u32::from(self.connector),
            self.mode.size(),
            self.mode.vrefresh(),
        )
    }
}

/// An output as `Plug` compares it: the connector, the size of its mode and its refresh rate.
pub type Key = (u32, (u16, u16), u32);

/// The first connected connector, with its first mode (the preferred one) and a CRTC for it.
pub fn find<D: ControlDevice>(card: &D) -> io::Result<Output> {
    find_all(card, true)?
        .into_iter()
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no connected output"))
}

/// Every connected connector that has a mode, each with the first mode (the preferred one) and a CRTC of
/// its own: a CRTC drives one connector, so a connector that finds none free is left out. With `probe` the
/// connectors are asked (which can take a while on a connector that has to be read); without it, what the
/// kernel knew already is what is said, which costs nothing and is what is looked at while the screen is up.
/// None connected is an empty list.
pub fn find_all<D: ControlDevice>(card: &D, probe: bool) -> io::Result<Vec<Output>> {
    let resources = card
        .resource_handles()
        .map_err(during("read the resources of the card"))?;
    let mut found: Vec<Output> = Vec::new();
    for &handle in resources.connectors() {
        let info = card
            .get_connector(handle, probe)
            .map_err(during("read a connector"))?;
        if info.state() != connector::State::Connected {
            continue;
        }
        let Some(&mode) = info.modes().first() else {
            continue;
        };
        let taken: Vec<crtc::Handle> = found.iter().map(|output| output.crtc).collect();
        let Some(crtc) = pick_crtc(card, &resources, &info, &taken)? else {
            continue;
        };
        found.push(Output {
            connector: handle,
            crtc,
            mode,
            name: name_of(&info),
        });
    }
    Ok(found)
}

fn name_of(info: &connector::Info) -> String {
    format!("{:?}-{}", info.interface(), info.interface_id())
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
        let state = format!("{:?}", info.state()).to_lowercase();
        let mode = info
            .modes()
            .first()
            .map(|mode| (mode.size().0, mode.size().1, mode.vrefresh()));
        lines.push(output_line(
            &name_of(&info),
            &state,
            mode,
            Some(handle) == used,
        ));
    }
    Ok(lines)
}

/// A CRTC for the connector that is not one of `taken`: the one it has now if it is free, or the first that
/// one of its encoders can use. `None` if there is none.
fn pick_crtc<D: ControlDevice>(
    card: &D,
    resources: &ResourceHandles,
    info: &connector::Info,
    taken: &[crtc::Handle],
) -> io::Result<Option<crtc::Handle>> {
    if let Some(encoder) = info.current_encoder()
        && let Some(crtc) = card
            .get_encoder(encoder)
            .map_err(during("read an encoder"))?
            .crtc()
        && !taken.contains(&crtc)
    {
        return Ok(Some(crtc));
    }
    for &encoder in info.encoders() {
        let encoder = card
            .get_encoder(encoder)
            .map_err(during("read an encoder"))?;
        let free = resources
            .filter_crtcs(encoder.possible_crtcs())
            .into_iter()
            .find(|crtc| !taken.contains(crtc));
        if free.is_some() {
            return Ok(free);
        }
    }
    Ok(None)
}
