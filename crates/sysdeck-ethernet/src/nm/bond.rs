//! Making a bond and taking it away: the profile of the bond, the profile that makes each
//! interface a member of it, and bringing them up.

use sysdeck_core::netconf::DeleteError;

use super::{profiles::PROFILE, *};
use crate::{
    bond::{self, valid_name},
    bond_form_draw::refusal_text,
    model::{Member, ProfileKind, clean},
};

type Section = HashMap<&'static str, Variant<'static>>;
type NewProfile = HashMap<&'static str, Section>;

const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";

impl NetworkManager {
    /// Makes the bond `name` with `members`, saves its profiles and brings it up. If a step
    /// fails, the profiles already made are taken away again, so nothing half-made stays.
    pub(super) async fn create_bond(
        &self,
        name: &str,
        mode: &str,
        members: &[Member],
    ) -> Result<(), String> {
        bond::check(name, mode, members.len(), &[]).map_err(refusal_text)?;
        for member in members {
            object(&member.path)?;
            if !valid_name(&member.name) {
                return Err(refusal_text(bond::Refusal::BadName));
            }
        }
        let mut made = Vec::new();
        let result = self.build_bond(name, mode, members, &mut made).await;
        if result.is_err() {
            for profile in made {
                let _ = self.delete_profile(&profile).await;
            }
        }
        result
    }

    async fn build_bond(
        &self,
        name: &str,
        mode: &str,
        members: &[Member],
        made: &mut Vec<String>,
    ) -> Result<(), String> {
        let master = self.add_profile(master_profile(name, mode)).await?;
        made.push(master.clone());
        let mut joins = Vec::new();
        for member in members {
            let profile = self.add_profile(member_profile(name, &member.name)).await?;
            made.push(profile.clone());
            joins.push((profile, member));
        }
        self.activate(&master, "/").await?;
        for (profile, member) in joins {
            self.activate(&profile, &member.path).await?;
        }
        Ok(())
    }

    /// Takes the bond `name` away: its profile, and the ones that make interfaces members
    /// of it. NetworkManager takes the bond itself down when its profile goes.
    pub(super) async fn delete_bond(&self, name: &str) -> Result<(), String> {
        if !valid_name(name) {
            return Err(refusal_text(bond::Refusal::BadName));
        }
        let profiles = self.profiles().await;
        let own = |kind, master: &Option<String>, interface: &Option<String>| match kind {
            ProfileKind::Bond => interface.as_deref() == Some(name),
            ProfileKind::Wired => master.as_deref() == Some(name),
        };
        let mut found: Vec<_> = profiles
            .iter()
            .filter(|p| own(p.kind, &p.master, &p.interface))
            .collect();
        // The bond goes first, so no traffic is left on it while its members are freed.
        found.sort_by_key(|p| p.kind != ProfileKind::Bond);
        if found.is_empty() {
            return Err(rust_i18n::t!("bond_not_found", name = name).into_owned());
        }
        for profile in found {
            self.delete_pinned(&profile.path, profile.uuid.as_deref())
                .await?;
        }
        Ok(())
    }

    /// Deletes a profile that was just read, but only if it is still the one that was read:
    /// the path can be handed out again, so the uuid is read again right before. A profile
    /// with no uuid cannot be told from another one and is left alone.
    async fn delete_pinned(&self, path: &str, uuid: Option<&str>) -> Result<(), String> {
        object(path)?;
        let changed = || rust_i18n::t!("profile_changed").into_owned();
        let uuid = uuid.ok_or_else(changed)?;
        sysdeck_core::netconf::delete(&self.connection, path, uuid)
            .await
            .map_err(|error| match error {
                DeleteError::Changed => changed(),
                DeleteError::Bus(reason) => reason,
            })
    }

    async fn add_profile(&self, profile: NewProfile) -> Result<String, String> {
        let path: OwnedObjectPath = self
            .proxy(SETTINGS_PATH, SETTINGS)
            .await
            .map_err(|e| describe(&e))?
            .call("AddConnection", &(profile,))
            .await
            .map_err(|e| describe(&e))?;
        Ok(path.to_string())
    }

    async fn delete_profile(&self, path: &str) -> Result<(), String> {
        object(path)?;
        self.proxy(path, PROFILE)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, ()>("Delete", &())
            .await
            .map_err(|e| describe(&e))
    }

    /// Activates a profile on a device (`/` lets NetworkManager choose or make it).
    async fn activate(&self, profile: &str, device: &str) -> Result<(), String> {
        let device = if device == "/" {
            ObjectPath::try_from("/").map_err(|e| e.to_string())?
        } else {
            object(device)?
        };
        let any = ObjectPath::try_from("/").map_err(|e| e.to_string())?;
        self.proxy(ROOT, MANAGER)
            .await
            .map_err(|e| describe(&e))?
            .call::<_, _, OwnedObjectPath>("ActivateConnection", &(object(profile)?, device, any))
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }
}

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The bond itself: its name, its mode and the default of taking an address from the
/// network, as a new connection to an interface does.
fn master_profile(name: &str, mode: &str) -> NewProfile {
    let name = clean(name);
    let options = HashMap::from([
        ("mode".to_owned(), mode.to_owned()),
        ("miimon".to_owned(), "100".to_owned()),
    ]);
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("bond")),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("bond", Section::from([("options", Variant::from(options))])),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// What makes the interface `member` a member of the bond `master`.
fn member_profile(master: &str, member: &str) -> NewProfile {
    let (master, member) = (clean(master), clean(member));
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&format!("{master} slave {member}"))),
                ("type", text("802-3-ethernet")),
                ("interface-name", text(&member)),
                ("master", text(&master)),
                ("slave-type", text("bond")),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("802-3-ethernet", Section::new()),
    ])
}

#[cfg(test)]
mod tests;
