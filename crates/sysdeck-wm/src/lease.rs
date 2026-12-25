//! `wp-drm-lease`: a program that drives a headset (virtual reality) is given the connector of
//! it, to draw straight on it. Only connectors the kernel says are not desktop monitors are
//! offered, so no program is ever given the screen the user works on, and only programs that are
//! not of a sandbox may ask. Each graphics card has its own leases, as the protocol has a device
//! for each card.

use std::collections::HashMap;

use sysdeck_compositor::backend::drm::{DrmDeviceFd, DrmNode, PlaneClaim};
use sysdeck_compositor::reexports::drm::control::{connector, crtc};
use sysdeck_compositor::wayland::drm_lease::{
    DrmLease, DrmLeaseBuilder, DrmLeaseHandler, DrmLeaseRequest, DrmLeaseState, LeaseRejected,
};

use crate::sandbox::trusted;
use crate::state::State;

/// The most leases at once, of all the cards: each holds a screen and a descriptor of a card.
const MOST_LEASES: usize = 4;

/// What a connector is leased with.
pub struct Ready {
    pub crtc: crtc::Handle,
    pub claim: PlaneClaim,
}

/// The leases of one card. The handles of its connectors and controllers mean something only
/// there: another card can have the same numbers.
pub struct CardLeases {
    state: DrmLeaseState,
    card: DrmDeviceFd,
    /// The connectors that may be leased, each with the controller and plane it would use.
    ready: HashMap<connector::Handle, Ready>,
    active: Vec<DrmLease>,
}

impl CardLeases {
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

/// The leases of every card, by the node of each.
#[derive(Default)]
pub struct Leases {
    cards: Vec<(DrmNode, CardLeases)>,
}

impl Leases {
    /// The leases of a card.
    pub fn of(&mut self, node: DrmNode) -> Option<&mut CardLeases> {
        self.cards
            .iter_mut()
            .find(|(known, _)| *known == node)
            .map(|(_, card)| card)
    }

    fn get(&self, node: DrmNode) -> Option<&CardLeases> {
        self.cards
            .iter()
            .find(|(known, _)| *known == node)
            .map(|(_, card)| card)
    }

    /// How many leases there are, of all the cards.
    fn active(&self) -> usize {
        self.cards.iter().map(|(_, card)| card.active.len()).sum()
    }
}

impl State {
    /// Offers the connectors that are not monitors, once a card is known: a device of the
    /// protocol for it.
    pub fn offer_leases(&mut self, node: DrmNode, card: DrmDeviceFd) {
        let created = DrmLeaseState::new_with_filter::<State, _>(&self.display, &node, trusted);
        match created {
            Ok(state) => {
                let leases = self.compat.leases.get_or_insert_with(Leases::default);
                leases.cards.push((node, CardLeases::new(state, card)));
            }
            Err(error) => eprintln!("sysdeck-wm: headsets cannot be leased: {error}"),
        }
    }
}

impl DrmLeaseHandler for State {
    fn drm_lease_state(&mut self, node: DrmNode) -> &mut DrmLeaseState {
        // The global only exists once these do.
        match self
            .compat
            .leases
            .as_mut()
            .and_then(|leases| leases.of(node))
        {
            Some(card) => &mut card.state,
            None => unreachable!("a lease was asked for before it was offered"),
        }
    }

    fn lease_request(
        &mut self,
        node: DrmNode,
        request: DrmLeaseRequest,
    ) -> Result<DrmLeaseBuilder, LeaseRejected> {
        let all = self.compat.leases.as_ref().ok_or_default()?;
        if all.active() >= MOST_LEASES {
            return Err(LeaseRejected::default());
        }
        let leases = all.get(node).ok_or_default()?;
        let mut builder = DrmLeaseBuilder::from_device_fd(leases.card.clone());
        for connector in request.connectors {
            let ready = leases.ready.get(&connector).ok_or_default()?;
            builder.add_connector(connector);
            builder.add_crtc(ready.crtc);
            builder.add_plane(ready.claim.plane(), ready.claim.clone());
        }
        Ok(builder)
    }

    fn new_active_lease(&mut self, node: DrmNode, lease: DrmLease) {
        if let Some(card) = self.compat.leases.as_mut().and_then(|l| l.of(node)) {
            card.active.push(lease);
        }
    }

    fn lease_destroyed(&mut self, node: DrmNode, lease_id: u32) {
        if let Some(card) = self.compat.leases.as_mut().and_then(|l| l.of(node)) {
            card.active.retain(|lease| lease.id() != lease_id);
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
