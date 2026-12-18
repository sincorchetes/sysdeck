//! The profiles NetworkManager has saved: which bridges and VLANs exist even when they are
//! not active, and which profiles make interfaces members of a bridge.

use sysdeck_core::netconf::{self, DeleteError};

use super::*;
use crate::{
    model::{LinkState, MemberProfile, Profile},
    parse::{MAX_PROFILES, Settings},
};

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
pub(super) const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";

/// What is saved that has to do with virtual interfaces.
#[derive(Default)]
pub(super) struct Saved {
    pub(super) virtuals: Vec<Profile>,
    pub(super) members: Vec<MemberProfile>,
}

impl Saved {
    /// The live interfaces with their profile, and a link for each saved one that has no
    /// device because it is not active.
    pub(super) fn attach(&self, mut live: Vec<Link>) -> Vec<Link> {
        for link in &mut live {
            if link.profile.is_none() {
                link.profile = self.of(&link.name, link.kind).map(|p| p.path.clone());
            }
            if link.kind == Kind::Pppoe
                && let Some(profile) = self.at(link.profile.as_deref())
            {
                link.name.clone_from(&profile.interface);
                link.parent.clone_from(&profile.parent);
                link.user.clone_from(&profile.user);
            }
        }
        for profile in &self.virtuals {
            if live
                .iter()
                .any(|l| l.name == profile.interface && l.kind == profile.kind)
            {
                continue;
            }
            let mut link = Link::new("", &profile.interface, profile.kind);
            link.state = LinkState::Disconnected;
            link.profile = Some(profile.path.clone());
            link.parent.clone_from(&profile.parent);
            link.vlan_id = profile.vlan_id;
            link.local.clone_from(&profile.local);
            link.remote.clone_from(&profile.remote);
            link.user.clone_from(&profile.user);
            link.members = self.members_of(&profile.interface);
            live.push(link);
        }
        live
    }

    /// The saved profile at `path`.
    fn at(&self, path: Option<&str>) -> Option<&Profile> {
        let path = path?;
        self.virtuals.iter().find(|p| p.path == path)
    }

    fn of(&self, name: &str, kind: Kind) -> Option<&Profile> {
        self.virtuals
            .iter()
            .find(|p| p.interface == name && p.kind == kind)
    }

    /// The interfaces whose profiles make them members of the bridge `name`.
    fn members_of(&self, name: &str) -> Vec<String> {
        self.members
            .iter()
            .filter(|m| m.master == name)
            .filter_map(|m| m.interface.clone())
            .collect()
    }
}

impl NetworkManager {
    /// The saved profiles that matter here. What cannot be read (a profile that went away,
    /// or a refusal) only means it is not listed.
    pub(super) async fn saved(&self) -> Saved {
        let mut saved = Saved::default();
        let Ok(mut paths) = self.profile_paths().await else {
            return saved;
        };
        paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        for path in paths.iter().take(MAX_PROFILES) {
            let Ok(settings) = self.settings_of(path.as_str()).await else {
                continue;
            };
            if let Some(profile) = parse::profile(path.as_str(), &settings) {
                saved.virtuals.push(profile);
            } else if let Some(member) = parse::member_profile(path.as_str(), &settings) {
                saved.members.push(member);
            }
        }
        saved
    }

    async fn profile_paths(&self) -> zbus::Result<Vec<OwnedObjectPath>> {
        self.proxy(SETTINGS_PATH, SETTINGS)
            .await?
            .call("ListConnections", &())
            .await
    }

    async fn settings_of(&self, path: &str) -> zbus::Result<Settings> {
        self.proxy(path, PROFILE)
            .await?
            .call("GetSettings", &())
            .await
    }

    pub(super) async fn add_profile(&self, profile: NewProfile) -> Result<String, String> {
        let path: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await
            .map_err(|e| describe(&e))?
            .call("AddConnection", &(profile,))
            .await
            .map_err(|e| describe(&e))?;
        Ok(path.to_string())
    }

    /// Deletes a profile that was just read, but only if it is still the one that was read:
    /// the path can be handed out again, so the uuid is read again right before. A profile
    /// with no uuid cannot be told from another one and is left alone.
    pub(super) async fn delete_pinned(&self, path: &str, uuid: Option<&str>) -> Result<(), String> {
        object(path)?;
        let changed = || rust_i18n::t!("profile_changed").into_owned();
        let uuid = uuid.ok_or_else(changed)?;
        netconf::delete(&self.connection, path, uuid)
            .await
            .map_err(|error| match error {
                DeleteError::Changed => changed(),
                DeleteError::Bus(reason) => reason,
            })
    }

    /// Deletes a profile that this process has just made, to undo a change that failed halfway.
    pub(super) async fn delete_profile(&self, path: &str) -> Result<(), String> {
        object(path)?;
        self.proxy(path, PROFILE)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("Delete", &())
            .await
            .map_err(|e| describe(&e))
    }
}

pub(super) type Section = HashMap<&'static str, Variant<'static>>;
pub(super) type NewProfile = HashMap<&'static str, Section>;
