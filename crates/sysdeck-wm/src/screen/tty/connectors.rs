//! What is plugged into the graphics card, and what is wanted of each.

use std::io;

use sysdeck_compositor::backend::drm::DrmDevice;
use sysdeck_compositor::backend::drm::hdr::HdrCapabilities;
use sysdeck_compositor::output::Mode as OutputMode;
use sysdeck_compositor::reexports::drm::control::{
    Device, Mode, ModeFlags, ModeTypeFlags, connector,
};
use sysdeck_monitors::{Entry, MAX_MODES, MAX_MONITORS, Side, Wish, automatic, is_built_in, pick};

use sysdeck_color::Display;

use super::edid::edid_of;
use super::lease::is_non_desktop;
use crate::wishes::Wishes;

/// A monitor that is plugged in.
pub struct Plugged {
    pub info: connector::Info,
    pub name: String,
    pub wish: Wish,
    /// The size wanted or else the one it prefers, at the rate wanted or else the highest.
    pub mode: Mode,
    /// The scale wanted, or else the one for its size, as a percentage.
    pub scale: u16,
    /// Whether it is to be driven.
    pub on: bool,
    /// What the monitor says of itself, if it says it.
    pub display: Option<Display>,
    /// What it says of HDR, from its EDID.
    pub hdr: Option<HdrCapabilities>,
}

/// What the monitors that are told to be the same as the first take from it: its size, to look
/// for a mode of that size, and its scale and its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub size: (u16, u16),
    pub scale: u16,
    pub rotation: Option<u16>,
}

/// The monitors connected, the one built into the computer first, and what the monitors that
/// are told to be the same take from the first (that of the card when there is no other, so
/// `anchor` is the one of another card if it has it). `prefix` goes before the name of each
/// connector, which is only told apart from that of another card by it. The rule that
/// something is always on is of the first card, whose prefix is empty.
pub fn plugged(
    drm: &DrmDevice,
    wishes: &Wishes,
    prefix: &str,
    anchor: Option<Anchor>,
) -> io::Result<(Vec<Plugged>, Option<Anchor>)> {
    let mut found: Vec<Plugged> = drm
        .resource_handles()?
        .connectors()
        .iter()
        .filter_map(|handle| drm.get_connector(*handle, true).ok())
        .filter(|info| info.state() == connector::State::Connected)
        .filter(|info| !is_non_desktop(drm, info))
        .filter_map(|info| {
            let name = format!(
                "{prefix}{}-{}",
                info.interface().as_str(),
                info.interface_id()
            );
            let wish = wishes.of(&name);
            let edid = edid_of(drm, &info);
            let mode = chosen(&info, wish)?;
            let millimeters = info.size().unwrap_or((0, 0));
            let scale = wish
                .scale
                .unwrap_or_else(|| automatic(mode.size(), millimeters));
            Some(Plugged {
                info,
                name,
                wish,
                mode,
                scale,
                on: wish.on,
                display: edid.display,
                hdr: edid.hdr,
            })
        })
        .take(MAX_MONITORS)
        .collect();
    found.sort_by_key(|plugged| !is_built_in(&plugged.name));
    if prefix.is_empty() {
        never_all_off(found.iter_mut().map(|plugged| &mut plugged.on));
    }
    let own = mirror_the_first(&mut found, anchor);
    Ok((found, own))
}

/// A monitor as the first is chosen among them: whether it is on, and the side it was told.
type Candidate = (bool, Option<Side>);

/// Which of the monitors is the first: the first that is on and was not told
/// where to go, else the first that is on and is not a mirror, else the first that is on.
fn first_of(monitors: &[Candidate]) -> Option<usize> {
    let at = |wanted: &dyn Fn(&Candidate) -> bool| monitors.iter().position(wanted);
    at(&|(on, side)| *on && side.is_none())
        .or_else(|| at(&|(on, side)| *on && *side != Some(Side::Same)))
        .or_else(|| at(&|(on, _)| *on))
}

/// A monitor told to be the same as the first takes its scale and its turn, and the mode of its
/// size if it has one, so that nothing has to be scaled; if not, its own, and what the first
/// shows is drawn scaled to fit. The first is the one of another card if `given` says it, else
/// the first of these. Returns what the first of these gives, for the cards after it.
fn mirror_the_first(found: &mut [Plugged], given: Option<Anchor>) -> Option<Anchor> {
    let sides: Vec<_> = found.iter().map(|p| (p.on, p.wish.side)).collect();
    let first = first_of(&sides);
    let own = first.and_then(|at| found.get(at)).map(|first| Anchor {
        size: first.mode.size(),
        scale: first.scale,
        rotation: first.wish.rotation,
    });
    let Some(Anchor {
        size,
        scale,
        rotation,
    }) = given.or(own)
    else {
        return own;
    };
    // With the first of another card, every mirror here takes from it, the first of these too.
    let skipped = first.filter(|_| given.is_none());
    let mirrors = found
        .iter_mut()
        .enumerate()
        .filter(|(at, plugged)| Some(*at) != skipped && plugged.on)
        .filter(|(_, plugged)| plugged.wish.side == Some(Side::Same));
    for (_, plugged) in mirrors {
        let wish = Wish {
            size: Some(size),
            ..plugged.wish
        };
        if let Some(mode) = chosen(&plugged.info, wish).filter(|mode| mode.size() == size) {
            plugged.mode = mode;
        }
        plugged.scale = scale;
        plugged.wish.rotation = rotation;
    }
    own
}

/// The mode to drive a monitor at: its size at the best rate there is, unless told otherwise.
/// A mode that is interlaced is only taken if there is no other.
fn chosen(info: &connector::Info, wish: Wish) -> Option<Mode> {
    let progressive = |mode: &&Mode| !mode.flags().contains(ModeFlags::INTERLACE);
    let mut usable: Vec<Mode> = info.modes().iter().filter(progressive).copied().collect();
    if usable.is_empty() {
        usable = info.modes().to_vec();
    }
    let offered: Vec<_> = usable.iter().map(|mode| told(*mode)).collect();
    let preferred = preferred(&usable).map(told);
    let picked = pick(&offered, preferred, wish.size, wish.rate)?;
    usable.into_iter().find(|mode| told(*mode) == picked)
}

/// With every monitor wanted off, there would be nothing to see: then all are on.
fn never_all_off<'a>(on: impl Iterator<Item = &'a mut bool>) {
    let on: Vec<_> = on.collect();
    if !on.iter().any(|on| **on) {
        on.into_iter().for_each(|on| *on = true);
    }
}

impl Plugged {
    /// What is said of it, driven or not.
    pub fn entry(&self, driven: Option<Mode>) -> Entry {
        let mut modes: Vec<_> = self.info.modes().iter().map(|m| told(*m)).collect();
        modes.dedup();
        modes.truncate(MAX_MODES);
        Entry {
            name: self.name.clone(),
            wish: Wish {
                on: driven.is_some(),
                ..self.wish
            },
            now: driven.map(told),
            now_scale: driven.map(|_| self.scale),
            modes,
        }
    }
}

fn told(mode: Mode) -> sysdeck_monitors::Mode {
    let (width, height) = mode.size();
    let refresh = u32::try_from(OutputMode::from(mode).refresh).unwrap_or(0);
    sysdeck_monitors::Mode {
        width,
        height,
        refresh,
    }
}

fn preferred(modes: &[Mode]) -> Option<Mode> {
    modes
        .iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| modes.first())
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_is_always_on() {
        let after = |mut on: Vec<bool>| {
            never_all_off(on.iter_mut());
            on
        };
        assert_eq!(after(vec![false, false]), [true, true]);
        assert_eq!(after(vec![false, true]), [false, true]);
        assert_eq!(after(vec![]), Vec::<bool>::new());
    }

    #[test]
    fn the_first_is_the_first_on_that_was_not_told_where_to_go() {
        let same = Some(Side::Same);
        let left = Some(Side::Left);
        // The first with no side wins over one before it that has one.
        assert_eq!(first_of(&[(true, left), (true, None)]), Some(1));
        // A monitor that is off is never the first.
        assert_eq!(first_of(&[(false, None), (true, None)]), Some(1));
        // With every one told, the first that is not a mirror; then any that is on.
        assert_eq!(first_of(&[(true, same), (true, left)]), Some(1));
        assert_eq!(first_of(&[(false, left), (true, same)]), Some(1));
        assert_eq!(first_of(&[(false, None)]), None);
        assert_eq!(first_of(&[]), None);
    }
}
