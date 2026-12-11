//! Which monitors are plugged in, at the mode each prefers: those that came are driven and
//! those that left are let go.

use std::error::Error;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags};
use smithay::backend::drm::DrmDevice;
use smithay::backend::drm::compositor::DrmCompositor;
use smithay::backend::drm::exporter::gbm::{GbmFramebufferExporter, NodeFilter};
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::drm::control::{
    Device, Mode, ModeTypeFlags, ResourceHandles, connector, crtc,
};

use super::Tty;
use super::monitor::Monitor;
use crate::state::State;

/// How long a monitor that left is still known to clients that are about to ask for it.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(5);

/// A monitor that is plugged in.
struct Plugged {
    info: connector::Info,
    mode: Mode,
}

impl Tty {
    /// Looks again at what is plugged in.
    pub fn scan(&mut self, state: &mut State) {
        let plugged = match plugged(&self.drm) {
            Ok(plugged) => plugged,
            Err(error) => return eprintln!("sysdeck-wm: could not look for monitors: {error}"),
        };
        let still = |monitor: &Monitor| {
            plugged
                .iter()
                .any(|p| p.info.handle() == monitor.connector && p.mode == monitor.mode)
        };
        let (kept, gone): (Vec<_>, Vec<_>) = self.monitors.drain(..).partition(still);
        self.monitors = kept;
        for monitor in gone {
            self.let_go(state, monitor);
        }
        for new in &plugged {
            let handle = new.info.handle();
            if self.monitors.iter().any(|m| m.connector == handle) {
                continue;
            }
            if let Err(error) = self.drive(state, new) {
                eprintln!("sysdeck-wm: a monitor was left off: {error}");
            }
        }
        state.needs_redraw = true;
    }

    fn drive(&mut self, state: &mut State, new: &Plugged) -> Result<(), Box<dyn Error>> {
        let resources = self.drm.resource_handles()?;
        let crtc = self
            .free_controller(&resources, &new.info)
            .ok_or("nothing can drive it")?;
        let surface = self
            .drm
            .create_surface(crtc, new.mode, &[new.info.handle()])?;
        let output = described(&new.info, new.mode);
        let compositor = DrmCompositor::new(
            &output,
            surface,
            None,
            GbmAllocator::new(
                self.gbm.clone(),
                GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
            ),
            GbmFramebufferExporter::new(self.gbm.clone(), NodeFilter::All),
            [Fourcc::Argb8888, Fourcc::Xrgb8888],
            self.formats.clone(),
            self.drm.cursor_size(),
            Some(self.gbm.clone()),
        )?;
        if !state.add_screen(&output) {
            return Err("there are too many".into());
        }
        let global = output.create_global::<State>(&state.display);
        self.monitors.push(Monitor {
            connector: new.info.handle(),
            crtc,
            mode: new.mode,
            output,
            global,
            compositor,
            queued: None,
            dirty: true,
            waiting: false,
        });
        Ok(())
    }

    fn free_controller(
        &self,
        resources: &ResourceHandles,
        info: &connector::Info,
    ) -> Option<crtc::Handle> {
        info.encoders()
            .iter()
            .filter_map(|handle| self.drm.get_encoder(*handle).ok())
            .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
            .find(|crtc| self.monitors.iter().all(|m| m.crtc != *crtc))
    }

    fn let_go(&self, state: &mut State, monitor: Monitor) {
        state.remove_screen(&monitor.output);
        let global = monitor.global;
        state.display.disable_global::<State>(global.clone());
        let timer = Timer::from_duration(FORGOTTEN_AFTER);
        let removed = self.events.insert_source(timer, move |_, _, app| {
            app.state.display.remove_global::<State>(global.clone());
            TimeoutAction::Drop
        });
        if let Err(error) = removed {
            eprintln!("sysdeck-wm: a monitor that left is still announced: {error}");
        }
    }
}

/// The monitors connected, the one built into the computer first: it is the one on the left.
fn plugged(drm: &DrmDevice) -> std::io::Result<Vec<Plugged>> {
    let mut found: Vec<Plugged> = drm
        .resource_handles()?
        .connectors()
        .iter()
        .filter_map(|handle| drm.get_connector(*handle, true).ok())
        .filter(|info| info.state() == connector::State::Connected)
        .filter_map(|info| {
            let mode = preferred(info.modes())?;
            Some(Plugged { info, mode })
        })
        .collect();
    found.sort_by_key(|plugged| !is_built_in(plugged.info.interface()));
    Ok(found)
}

fn preferred(modes: &[Mode]) -> Option<Mode> {
    modes
        .iter()
        .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or_else(|| modes.first())
        .copied()
}

fn is_built_in(interface: connector::Interface) -> bool {
    use connector::Interface::{DSI, EmbeddedDisplayPort, LVDS};
    matches!(interface, EmbeddedDisplayPort | LVDS | DSI)
}

fn described(info: &connector::Info, mode: Mode) -> Output {
    let (width, height) = info.size().unwrap_or((0, 0));
    let side = |millimeters: u32| i32::try_from(millimeters).unwrap_or(0);
    let output = Output::new(
        format!("{}-{}", info.interface().as_str(), info.interface_id()),
        PhysicalProperties {
            size: (side(width), side(height)).into(),
            subpixel: Subpixel::Unknown,
            make: "unknown".into(),
            model: "unknown".into(),
            serial_number: String::new(),
        },
    );
    let mode = OutputMode::from(mode);
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output.set_preferred(mode);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_of_a_laptop_is_built_in_and_a_tv_is_not() {
        use connector::Interface::{DSI, DisplayPort, EmbeddedDisplayPort, HDMIA, LVDS, Virtual};
        assert!(
            [EmbeddedDisplayPort, LVDS, DSI]
                .into_iter()
                .all(is_built_in)
        );
        assert!(![HDMIA, DisplayPort, Virtual].into_iter().any(is_built_in));
    }
}
