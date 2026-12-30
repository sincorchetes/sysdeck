//! Which interfaces are already members of a bridge or a bond, looked for in every device
//! and not only in those the panel shows (finding A-62 of the audit of 2026-12-29): a bridge
//! past the first of them did not mark its members, and one of them could be put in a new
//! bridge, which takes it out of the one it was in.

use super::*;
use crate::model::{Base, Member};

/// The most devices looked at for their members: a host with containers and machines has
/// many, and each is one call.
pub(super) const MAX_SCANNED: usize = 1024;

impl NetworkManager {
    /// The members of the bridges and bonds among `devices`, up to [`MAX_SCANNED`].
    pub(super) async fn members_in(&self, devices: &[OwnedObjectPath]) -> HashSet<String> {
        let mut in_use = HashSet::new();
        for path in devices.iter().take(MAX_SCANNED) {
            in_use.extend(self.members_of(path.as_str()).await);
        }
        in_use
    }

    /// The members of every bridge and bond, read now.
    pub(super) async fn members_now(&self) -> zbus::Result<HashSet<String>> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        Ok(self.members_in(&devices).await)
    }

    /// What the device at `path` holds, if it is a bridge or a bond.
    pub(super) async fn members_of(&self, path: &str) -> Vec<String> {
        let Ok(device) = self.all(path, DEVICE).await else {
            return Vec::new();
        };
        let Some(candidate) = parse::candidate(path, &device) else {
            return Vec::new();
        };
        let interface = match candidate.base {
            Base::Wired => return Vec::new(),
            Base::Bridge => BRIDGE,
            Base::Bond => BOND,
        };
        self.all(path, interface)
            .await
            .map(|own| parse::slaves(&own))
            .unwrap_or_default()
    }

    /// Refuses a member that a bridge or a bond holds now, right before the bridge is made.
    pub(super) async fn check_free(&self, members: &[Member]) -> Result<(), String> {
        let in_use = self.members_now().await.map_err(|e| describe(&e))?;
        match members.iter().find(|m| in_use.contains(&m.path)) {
            Some(member) => Err(rust_i18n::t!("member_taken", name = member.name).into_owned()),
            None => Ok(()),
        }
    }
}
