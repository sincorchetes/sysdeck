//! Lighting a monitor that was plugged in, and letting go of one that left.

use super::*;
use crate::color_management::describe_driven;
use crate::color_policy::Mode;

use super::super::hdr::card::first_try;
use super::super::hdr::{creation_formats, driven_in_hdr, wants_hdr};
use super::super::late::Late;
use super::super::retry::Retry;

impl Tty {
    pub(super) fn drive(&mut self, state: &mut State, new: &Plugged) -> Result<(), Box<dyn Error>> {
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
        // Asked for, and the monitor says it takes HDR10: its output is made with ten bits.
        let wanted = wants_hdr(Mode::current(), new.display.as_ref(), new.hdr.as_ref());
        // If the card cannot take one more monitor at the bandwidth it has, the manager draws the
        // others again without their overlay planes, then with modifiers that do not depend on the
        // card: it is given what they show, so that they do not go black.
        let scanout = on_renderer!(self, renderer => {
            let shown = all_shown(
                &self.monitors,
                renderer,
                &mut self.painter,
                &mut self.cursor,
                state,
            );
            let mut outputs = self.outputs.lock();
            let connectors = [new.info.handle()];
            match wanted {
                Some(_) => outputs.initialize_output_with_formats(
                    crtc,
                    new.mode,
                    &connectors,
                    &output,
                    None,
                    creation_formats(),
                    renderer,
                    &shown,
                ),
                None => outputs.initialize_output(
                    crtc,
                    new.mode,
                    &connectors,
                    &output,
                    None,
                    renderer,
                    &shown,
                ),
            }
            .map_err(Box::<dyn Error>::from)
        })?;
        let mut scanout = scanout;
        let hdr = if wanted.is_some() {
            let (hdr, notes) = first_try(&mut scanout, wanted);
            notes
                .iter()
                .for_each(|note| eprintln!("sysdeck-wm: {}: {note}", new.name));
            describe_driven(&output, new.display.as_ref(), driven_in_hdr(hdr));
            hdr
        } else {
            Default::default()
        };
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
            retrying: false,
            late: Late::from_env(),
            holding: false,
            retry: Retry::default(),
            tearing_refused: false,
            tinted: None,
            gamut: super::super::gamut::plan(new.display.as_ref()),
            corrected: false,
            display: new.display.clone(),
            hdr_wanted: wanted,
            hdr,
            hdr_confirmed: false,
        });
        Ok(())
    }

    /// A controller no monitor uses and no headset is using; one that only waits to be leased
    /// is the last choice.
    pub(super) fn free_controller(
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
    pub(super) fn withdraw(&self, state: &mut State, monitor: Monitor) {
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
