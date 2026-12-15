//! What is plugged into the graphics card, and what is wanted of each.

use std::io;

use smithay::backend::drm::DrmDevice;
use smithay::output::Mode as OutputMode;
use smithay::reexports::drm::control::{Device, Mode, ModeFlags, ModeTypeFlags, connector};
use sysdeck_monitors::{Entry, MAX_MODES, MAX_MONITORS, Side, Wish, automatic, is_built_in, pick};

use sysdeck_color::Display;

use super::edid::display_of;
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
}

/// The monitors connected, the one built into the computer first. `prefix` goes before the
/// name of each connector, which is only told apart from that of another card by it. The rule
/// that something is always on is of the first card, whose prefix is empty.
pub fn plugged(drm: &DrmDevice, wishes: &Wishes, prefix: &str) -> io::Result<Vec<Plugged>> {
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
            let display = display_of(drm, &info);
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
                display,
            })
        })
        .take(MAX_MONITORS)
        .collect();
    found.sort_by_key(|plugged| !is_built_in(&plugged.name));
    if prefix.is_empty() {
        never_all_off(found.iter_mut().map(|plugged| &mut plugged.on));
    }
    mirror_the_first(&mut found);
    Ok(found)
}

/// A monitor told to be the same as the first takes its scale and its turn, and the mode of its
/// size if it has one, so that nothing has to be scaled; if not, its own, and what the first
/// shows is drawn scaled to fit.
fn mirror_the_first(found: &mut [Plugged]) {
    let first = found
        .iter()
        .position(|plugged| plugged.on && plugged.wish.side.is_none())
        .or_else(|| {
            found
                .iter()
                .position(|plugged| plugged.on && plugged.wish.side != Some(Side::Same))
        })
        .or_else(|| found.iter().position(|plugged| plugged.on));
    let Some((size, scale, rotation)) = first
        .and_then(|at| found.get(at))
        .map(|first| (first.mode.size(), first.scale, first.wish.rotation))
    else {
        return;
    };
    let mirrors = found
        .iter_mut()
        .enumerate()
        .filter(|(at, plugged)| Some(*at) != first && plugged.on)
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
}
