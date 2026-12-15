//! Matching what is driven to what is plugged in and wanted: monitors that came or were turned
//! on are driven, those that left or were turned off are let go, and the others take the mode
//! asked for.

use std::error::Error;
use std::time::Duration;

use smithay::backend::renderer::gles::GlesRenderer;
use smithay::output::{Mode as OutputMode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::drm::control::{Device, ResourceHandles, connector, crtc};
use smithay::utils::Transform;

use super::super::dmabuf;
use super::Tty;
use super::connectors::{Anchor, Plugged, plugged};
use super::monitor::{Monitor, all_shown};
use crate::color_management::describe_screen;
use crate::state::State;

/// How long a monitor that left is still known to clients that are about to ask for it.
const FORGOTTEN_AFTER: Duration = Duration::from_secs(5);

impl Tty {
    /// Looks again at what is plugged in. `seen_elsewhere`: another card has a monitor that is
    /// driven, so this one is not made to drive one that was not wanted just to have something
    /// to show. `anchor` is what the first card's first monitor gives the mirrors; what this
    /// card's own first gives is returned if this is the first card, for the others.
    pub fn scan(
        &mut self,
        state: &mut State,
        seen_elsewhere: bool,
        anchor: Option<Anchor>,
    ) -> Option<Anchor> {
        let (plugged, own) =
            match plugged(self.outputs.device(), &state.wishes, &self.prefix, anchor) {
                Ok(found) => found,
                Err(error) => {
                    eprintln!("sysdeck-wm: could not look for monitors: {error}");
                    return None;
                }
            };
        self.let_go_of_the_others(state, &plugged);
        self.change_modes(state, &plugged);
        for new in plugged.iter().filter(|new| new.on) {
            self.drive_if_not(state, new);
        }
        // Better one that was not wanted than none to see.
        let nothing = self.monitors.is_empty() && !seen_elsewhere;
        if let (true, Some(first)) = (nothing, plugged.first()) {
            self.drive_if_not(state, first);
        }
        self.rescale(&plugged);
        self.offer_leases(state);
        self.seen = plugged
            .iter()
            .map(|p| {
                let driven = self.monitor_at(p.info.handle());
                p.entry(driven.map(|monitor| monitor.mode))
            })
            .collect();
        self.tint(state);
        own.filter(|_| self.index == 0)
    }

    fn monitor_at(&self, connector: connector::Handle) -> Option<&Monitor> {
        self.monitors.iter().find(|m| m.connector == connector)
    }

    fn let_go_of_the_others(&mut self, state: &mut State, plugged: &[Plugged]) {
        let wanted = |monitor: &Monitor| {
            plugged
                .iter()
                .any(|p| p.info.handle() == monitor.connector && p.on)
        };
        let (kept, gone): (Vec<_>, Vec<_>) = self.monitors.drain(..).partition(wanted);
        self.monitors = kept;
        for monitor in gone {
            // Turned off and not unplugged: the user asked, and is followed.
            let turned_off = plugged.iter().any(|p| p.info.handle() == monitor.connector);
            if turned_off {
                state.turn_off_screen(&monitor.output);
            } else {
                state.remove_screen(&monitor.output);
            }
            self.withdraw(state, monitor);
        }
    }

    fn change_modes(&mut self, state: &State, plugged: &[Plugged]) {
        let changes: Vec<_> = self
            .monitors
            .iter()
            .enumerate()
            .filter_map(|(index, monitor)| {
                let found = plugged
                    .iter()
                    .find(|p| p.info.handle() == monitor.connector);
                let mode = found.map(|p| p.mode).filter(|mode| *mode != monitor.mode)?;
                Some((index, mode))
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let mut renderer = match self.gpus.single_renderer(&self.node) {
            Ok(renderer) => renderer,
            Err(error) => {
                return eprintln!("sysdeck-wm: no renderer to change the modes: {error}");
            }
        };
        for (index, mode) in changes {
            let gles: &mut GlesRenderer = renderer.as_mut();
            // If the card cannot take the mode at the bandwidth it has, the manager draws the
            // other monitors again without their overlay planes: it is given what they show.
            let shown = all_shown(
                &self.monitors,
                gles,
                &mut self.painter,
                &mut self.cursor,
                state,
            );
            let Some(monitor) = self.monitors.get_mut(index) else {
                continue;
            };
            if let Err(error) = monitor.scanout.use_mode(mode, gles, &shown) {
                eprintln!("sysdeck-wm: a monitor kept its mode: {error}");
                continue;
            }
            monitor.mode = mode;
            let mode = OutputMode::from(mode);
            monitor
                .output
                .change_current_state(Some(mode), None, None, None);
            monitor.output.set_preferred(mode);
        }
    }

    fn rescale(&self, plugged: &[Plugged]) {
        for monitor in &self.monitors {
            let found = plugged
                .iter()
                .find(|p| p.info.handle() == monitor.connector);
            if let Some(wanted) = found {
                set_scale(&monitor.output, wanted.scale);
                set_rotation(&monitor.output, wanted.wish.rotation);
            }
        }
    }

    fn drive_if_not(&mut self, state: &mut State, new: &Plugged) {
        if self.monitor_at(new.info.handle()).is_none()
            && let Err(error) = self.drive(state, new)
        {
            eprintln!("sysdeck-wm: {} was left off: {error}", new.name);
        }
    }

    fn drive(&mut self, state: &mut State, new: &Plugged) -> Result<(), Box<dyn Error>> {
        let resources = self.outputs.device().resource_handles()?;
        // The leases of this card: the numbers of the controllers of another mean nothing here.
        let mut leases = state
            .compat
            .leases
            .as_mut()
            .and_then(|all| all.of(self.node));
        let (held, leased) = leases
            .as_ref()
            .map_or((Vec::new(), Vec::new()), |l| (l.held(), l.leased()));
        let crtc = self
            .free_controller(&resources, &new.info, &held, &leased)
            .ok_or("nothing can drive it")?;
        // A headset waiting for a controller gives it up; one in use is left alone.
        if let Some(leases) = leases.as_mut() {
            leases.free(crtc);
        }
        let output = described(new);
        let mut renderer = self.gpus.single_renderer(&self.node)?;
        let gles: &mut GlesRenderer = renderer.as_mut();
        // If the card cannot take one more monitor at the bandwidth it has, the manager draws the
        // others again without their overlay planes, then with modifiers that do not depend on the
        // card: it is given what they show, so that they do not go black.
        let shown = all_shown(
            &self.monitors,
            gles,
            &mut self.painter,
            &mut self.cursor,
            state,
        );
        let scanout = self.outputs.lock().initialize_output(
            crtc,
            new.mode,
            &[new.info.handle()],
            &output,
            None,
            gles,
            &shown,
        )?;
        let feedback = scanout.with_compositor(|compositor| {
            dmabuf::surface_feedback(self.node, compositor.surface(), &self.formats)
        });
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
            scanout,
            feedback,
            queued: None,
            dirty: true,
            waiting: false,
            tearing_refused: false,
            tinted: None,
            gamut: super::gamut::plan(new.display.as_ref()),
            corrected: false,
        });
        Ok(())
    }

    /// A controller no monitor uses and no headset is using; one that only waits to be leased
    /// is the last choice.
    fn free_controller(
        &self,
        resources: &ResourceHandles,
        info: &connector::Info,
        held: &[crtc::Handle],
        leased: &[crtc::Handle],
    ) -> Option<crtc::Handle> {
        let free: Vec<_> = info
            .encoders()
            .iter()
            .filter_map(|handle| self.outputs.device().get_encoder(*handle).ok())
            .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
            .filter(|crtc| self.monitors.iter().all(|m| m.crtc != *crtc))
            .filter(|crtc| !leased.contains(crtc))
            .collect();
        free.iter()
            .find(|crtc| !held.contains(crtc))
            .or_else(|| free.first())
            .copied()
    }

    /// Stops announcing a monitor that is gone.
    fn withdraw(&self, state: &mut State, monitor: Monitor) {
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

fn described(new: &Plugged) -> Output {
    let (width, height) = new.info.size().unwrap_or((0, 0));
    let side = |millimeters: u32| i32::try_from(millimeters).unwrap_or(0);
    let output = Output::new(
        new.name.clone(),
        PhysicalProperties {
            size: (side(width), side(height)).into(),
            subpixel: Subpixel::Unknown,
            make: "unknown".into(),
            model: "unknown".into(),
            serial_number: String::new(),
        },
    );
    let mode = OutputMode::from(new.mode);
    output.change_current_state(Some(mode), None, None, Some((0, 0).into()));
    output.set_preferred(mode);
    set_scale(&output, new.scale);
    set_rotation(&output, new.wish.rotation);
    describe_screen(&output, new.display.as_ref());
    output
}

/// Turns what a screen shows, in degrees counter-clockwise as `wl_output` counts them.
fn set_rotation(output: &Output, degrees: Option<u16>) {
    let transform = match degrees {
        Some(90) => Transform::_90,
        Some(180) => Transform::_180,
        Some(270) => Transform::_270,
        _ => Transform::Normal,
    };
    if output.current_transform() != transform {
        output.change_current_state(None, Some(transform), None, None);
    }
}

fn set_scale(output: &Output, percent: u16) {
    let scale = f64::from(percent) / 100.0;
    if output.current_scale().fractional_scale() != scale {
        output.change_current_state(None, None, Some(Scale::Fractional(scale)), None);
    }
}
