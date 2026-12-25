//! Which connectors are headsets rather than monitors, and what each would be leased with.

use std::collections::HashMap;

use sysdeck_compositor::reexports::drm::control::{Device, connector, crtc};

use super::Tty;
use crate::lease::Ready;
use crate::state::State;

/// The most properties of a connector looked at: what the kernel says is not trusted either.
const MOST_PROPERTIES: usize = 128;

/// Whether the kernel says a connector is not a desktop monitor (a headset), by its property.
pub fn is_non_desktop(card: &impl Device, info: &connector::Info) -> bool {
    let Ok(set) = card.get_properties(info.handle()) else {
        return false;
    };
    let (ids, values) = set.as_props_and_values();
    ids.iter()
        .zip(values)
        .take(MOST_PROPERTIES)
        .any(|(id, value)| {
            let named = card
                .get_property(*id)
                .is_ok_and(|property| property.name().to_bytes() == b"non-desktop");
            named && *value == 1
        })
}

impl Tty {
    /// Offers the headsets that are plugged into this card and stops offering those that left.
    pub fn offer_leases(&mut self, state: &mut State) {
        let Some(leases) = state
            .compat
            .leases
            .as_mut()
            .and_then(|all| all.of(self.node))
        else {
            return;
        };
        let Ok(resources) = self.outputs.device().resource_handles() else {
            return;
        };
        let here: HashMap<connector::Handle, connector::Info> = resources
            .connectors()
            .iter()
            .filter_map(|handle| self.outputs.device().get_connector(*handle, true).ok())
            .filter(|info| info.state() == connector::State::Connected)
            .filter(|info| is_non_desktop(self.outputs.device(), info))
            .map(|info| (info.handle(), info))
            .collect();
        for gone in leases
            .offered()
            .into_iter()
            .filter(|c| !here.contains_key(c))
        {
            leases.withdraw(gone);
        }
        for (handle, info) in &here {
            if leases.is_offered(*handle) {
                continue;
            }
            let held = leases.held();
            if let Some(ready) = self.ready_to_lease(&resources, info, &held) {
                let name = format!(
                    "{}{}-{}",
                    self.prefix,
                    info.interface().as_str(),
                    info.interface_id()
                );
                leases.offer(*handle, name, ready);
            }
        }
    }

    /// A controller no monitor and no other headset uses, with its main plane.
    fn ready_to_lease(
        &self,
        resources: &sysdeck_compositor::reexports::drm::control::ResourceHandles,
        info: &connector::Info,
        held: &[crtc::Handle],
    ) -> Option<Ready> {
        let crtc = info
            .encoders()
            .iter()
            .filter_map(|handle| self.outputs.device().get_encoder(*handle).ok())
            .flat_map(|encoder| resources.filter_crtcs(encoder.possible_crtcs()))
            .find(|crtc| self.monitors.iter().all(|m| m.crtc != *crtc) && !held.contains(crtc))?;
        let plane = self
            .outputs
            .device()
            .planes(&crtc)
            .ok()?
            .primary
            .first()?
            .handle;
        let claim = self.outputs.device().claim_plane(plane, crtc)?;
        Some(Ready { crtc, claim })
    }
}
