//! `wp-drm-lease`: a program that drives a headset (virtual reality) is given the connector of
//! it, to draw straight on it. Only connectors the kernel says are not desktop monitors are
//! offered, so no program is ever given the screen the user works on, and only programs that are
//! not of a sandbox may ask.

use std::collections::HashMap;

use smithay::backend::drm::{DrmDeviceFd, DrmNode, PlaneClaim};
use smithay::reexports::drm::control::{connector, crtc};
use smithay::wayland::drm_lease::{
    DrmLease, DrmLeaseBuilder, DrmLeaseHandler, DrmLeaseRequest, DrmLeaseState, LeaseRejected,
};

use crate::sandbox::trusted;
use crate::state::State;

/// The most leases at once: each holds a screen and a descriptor of the card.
const MOST_LEASES: usize = 4;

/// What a connector is leased with.
pub struct Ready {
    pub crtc: crtc::Handle,
    pub claim: PlaneClaim,
}

pub struct Leases {
    state: DrmLeaseState,
    card: DrmDeviceFd,
    /// The connectors that may be leased, each with the controller and plane it would use.
    ready: HashMap<connector::Handle, Ready>,
    active: Vec<DrmLease>,
}

impl Leases {
    fn new(state: DrmLeaseState, card: DrmDeviceFd) -> Self {
        Self {
            state,
            card,
            ready: HashMap::new(),
            active: Vec::new(),
        }
    }

    pub fn is_offered(&self, connector: connector::Handle) -> bool {
        self.ready.contains_key(&connector)
    }

    /// The controllers that are held for a connector, to be leased or already.
    pub fn held(&self) -> Vec<crtc::Handle> {
        self.ready.values().map(|ready| ready.crtc).collect()
    }

    /// The controllers a lease is using now.
    pub fn leased(&self) -> Vec<crtc::Handle> {
        self.active
            .iter()
            .flat_map(|lease| lease.crtcs().copied())
            .collect()
    }

    /// Starts announcing a connector.
    pub fn offer(&mut self, connector: connector::Handle, name: String, ready: Ready) {
        self.state
            .add_connector::<State>(connector, name.clone(), name);
        self.ready.insert(connector, ready);
    }

    /// Stops announcing a connector; a lease that has it is ended.
    pub fn withdraw(&mut self, connector: connector::Handle) {
        self.state.withdraw_connector(connector);
        self.ready.remove(&connector);
    }

    /// The connectors that are announced.
    pub fn offered(&self) -> Vec<connector::Handle> {
        self.ready.keys().copied().collect()
    }

    /// Withdraws what held this controller, as a monitor is to be driven with it.
    pub fn free(&mut self, crtc: crtc::Handle) {
        let held: Vec<_> = self
            .ready
            .iter()
            .filter(|(_, ready)| ready.crtc == crtc)
            .map(|(connector, _)| *connector)
            .collect();
        held.into_iter()
            .for_each(|connector| self.withdraw(connector));
    }
}

impl State {
    /// Offers the connectors that are not monitors, once the card is known.
    pub fn offer_leases(&mut self, node: DrmNode, card: DrmDeviceFd) {
        let created = DrmLeaseState::new_with_filter::<State, _>(&self.display, &node, trusted);
        match created {
            Ok(state) => self.compat.leases = Some(Leases::new(state, card)),
            Err(error) => eprintln!("sysdeck-wm: headsets cannot be leased: {error}"),
        }
    }
}

impl DrmLeaseHandler for State {
    fn drm_lease_state(&mut self, _: DrmNode) -> &mut DrmLeaseState {
        // The global only exists once these do.
        match &mut self.compat.leases {
            Some(leases) => &mut leases.state,
            None => unreachable!("a lease was asked for before it was offered"),
        }
    }

    fn lease_request(
        &mut self,
        _: DrmNode,
        request: DrmLeaseRequest,
    ) -> Result<DrmLeaseBuilder, LeaseRejected> {
        let leases = self.compat.leases.as_ref().ok_or_default()?;
        if leases.active.len() >= MOST_LEASES {
            return Err(LeaseRejected::default());
        }
        let mut builder = DrmLeaseBuilder::from_device_fd(leases.card.clone());
        for connector in request.connectors {
            let ready = leases.ready.get(&connector).ok_or_default()?;
            builder.add_connector(connector);
            builder.add_crtc(ready.crtc);
            builder.add_plane(ready.claim.plane(), ready.claim.clone());
        }
        Ok(builder)
    }

    fn new_active_lease(&mut self, _: DrmNode, lease: DrmLease) {
        if let Some(leases) = &mut self.compat.leases {
            leases.active.push(lease);
        }
    }

    fn lease_destroyed(&mut self, _: DrmNode, lease_id: u32) {
        if let Some(leases) = &mut self.compat.leases {
            leases.active.retain(|lease| lease.id() != lease_id);
        }
    }
}

/// `Option` to a refusal of a lease.
trait OrRefuse<T> {
    fn ok_or_default(self) -> Result<T, LeaseRejected>;
}

impl<T> OrRefuse<T> for Option<T> {
    fn ok_or_default(self) -> Result<T, LeaseRejected> {
        self.ok_or_else(LeaseRejected::default)
    }
}
