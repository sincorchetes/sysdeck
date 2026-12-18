//! What the keys that connect and delete do.

use super::VpnPanel;
use crate::{
    model::{Pinned, VpnState},
    nm::Command,
};

impl VpnPanel {
    /// Moves the cursor, and stops at the ends.
    pub(super) fn step(&mut self, delta: isize) {
        let vpns = self.vpns();
        if vpns.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(vpns.len() - 1);
        self.selected = Some(vpns[to].profile.clone());
    }

    /// Connects the VPN under the cursor, or takes it down if it is up.
    pub(super) fn toggle(&mut self) {
        let Some(vpn) = self.current() else {
            return;
        };
        let command = match (vpn.state, &vpn.active) {
            (VpnState::Inactive, _) => Command::Connect {
                profile: vpn.profile.clone(),
            },
            (VpnState::Connected | VpnState::Connecting, Some(active)) => Command::Disconnect {
                active: active.clone(),
            },
            _ => return,
        };
        self.send(command);
    }

    pub(super) fn ask_to_delete(&mut self) {
        self.deleting = self.current().and_then(Pinned::of);
    }

    pub(super) fn delete(&mut self, pinned: Pinned) {
        self.send(Command::Delete {
            profile: pinned.profile,
            uuid: pinned.uuid,
        });
    }

    pub(super) fn finish(&mut self, result: Result<(), String>) {
        self.pending = self.pending.saturating_sub(1);
        if let Err(reason) = result {
            self.notice = Some(reason);
            // The plugins that were waited for are not coming: asking again must be possible.
            self.stop_waiting_for_plugins();
        }
    }
}
