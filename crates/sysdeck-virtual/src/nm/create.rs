//! Making a bridge or a VLAN and taking it away: the profile of the interface, the profile
//! that makes each interface a member of a bridge, and bringing them up.

use rust_i18n::t;

use super::*;
use super::{
    builders::{bridge_profile, member_profile, pppoe_profile, tunnel_profile, vlan_profile},
    command::TunnelSpec,
};
use crate::{
    make::{self, Refusal, valid_name},
    model::{Member, Secret},
};

/// The sentence for a refusal.
pub fn refusal_text(refusal: Refusal) -> String {
    match refusal {
        Refusal::BadName => t!("make_bad_name"),
        Refusal::NameTaken => t!("make_name_taken"),
        Refusal::NoMembers => t!("make_no_members"),
        Refusal::TooManyMembers => t!("make_too_many"),
        Refusal::BadId => t!("make_bad_id"),
        Refusal::BadLabel => t!("make_bad_label"),
        Refusal::NoUser => t!("make_no_user"),
        Refusal::BadText => t!("make_bad_text"),
        Refusal::BadAddress => t!("make_bad_address"),
        Refusal::NoRemote => t!("make_no_remote"),
        Refusal::BadVni => t!("make_bad_vni"),
    }
    .into_owned()
}

impl NetworkManager {
    /// Makes the bridge `name` with `members`, saves its profiles and brings it up. If a
    /// step fails, the profiles already made are taken away again, so nothing half-made
    /// stays.
    pub(super) async fn create_bridge(
        &self,
        name: &str,
        stp: bool,
        members: &[Member],
    ) -> Result<(), String> {
        make::check_bridge(name, members.len(), &[]).map_err(refusal_text)?;
        for member in members {
            object(&member.path)?;
            if !valid_name(&member.name) {
                return Err(refusal_text(Refusal::BadName));
            }
        }
        self.check_free(members).await?;
        let mut made = Vec::new();
        let result = self.build_bridge(name, stp, members, &mut made).await;
        self.undo_if_failed(&result, made).await;
        result
    }

    async fn build_bridge(
        &self,
        name: &str,
        stp: bool,
        members: &[Member],
        made: &mut Vec<String>,
    ) -> Result<(), String> {
        let master = self.add_profile(bridge_profile(name, stp)).await?;
        made.push(master.clone());
        let mut joins = Vec::new();
        for member in members {
            let profile = self.add_profile(member_profile(name, &member.name)).await?;
            made.push(profile.clone());
            joins.push((profile, member));
        }
        self.activate(&master, "").await?;
        for (profile, member) in joins {
            self.activate(&profile, &member.path).await?;
        }
        Ok(())
    }

    /// Makes the PPPoE connection `name` on `parent`, saves its profile and brings it up.
    pub(super) async fn create_pppoe(
        &self,
        name: &str,
        parent: &Member,
        user: &str,
        password: Option<&Secret>,
        service: &str,
    ) -> Result<(), String> {
        let secret = password.map_or("", Secret::expose);
        make::check_pppoe(name, user, secret, service, &[]).map_err(refusal_text)?;
        object(&parent.path)?;
        if !valid_name(&parent.name) {
            return Err(refusal_text(Refusal::BadName));
        }
        let profile = pppoe_profile(name, &parent.name, user, password, service);
        let profile = self.add_profile(profile).await?;
        let result = self.activate(&profile, &parent.path).await;
        self.undo_if_failed(&result, vec![profile]).await;
        result
    }

    /// Makes a tunnel, saves its profile and brings it up. NetworkManager makes the device.
    pub(super) async fn create_tunnel(&self, spec: &TunnelSpec) -> Result<(), String> {
        make::check_tunnel(
            spec.tunnel,
            &spec.name,
            &spec.local,
            &spec.remote,
            spec.id,
            &[],
        )
        .map_err(refusal_text)?;
        if let Some(parent) = &spec.parent {
            object(&parent.path)?;
            if !valid_name(&parent.name) {
                return Err(refusal_text(Refusal::BadName));
            }
        }
        let parent = spec.parent.as_ref().map(|p| p.name.as_str());
        let profile = tunnel_profile(
            spec.tunnel,
            &spec.name,
            parent,
            &spec.local,
            &spec.remote,
            spec.id,
        );
        let profile = self.add_profile(profile).await?;
        let result = self.activate(&profile, "").await;
        self.undo_if_failed(&result, vec![profile]).await;
        result
    }
    /// Makes the VLAN `name` with id `id` on `parent` and brings it up.
    pub(super) async fn create_vlan(
        &self,
        name: &str,
        parent: &Member,
        id: u32,
    ) -> Result<(), String> {
        make::check_vlan(name, id, &[]).map_err(refusal_text)?;
        object(&parent.path)?;
        if !valid_name(&parent.name) {
            return Err(refusal_text(Refusal::BadName));
        }
        let profile = self
            .add_profile(vlan_profile(name, &parent.name, id))
            .await?;
        let result = self.activate(&profile, "").await;
        self.undo_if_failed(&result, vec![profile]).await;
        result
    }

    async fn undo_if_failed(&self, result: &Result<(), String>, made: Vec<String>) {
        if result.is_err() {
            for profile in made {
                let _ = self.delete_profile(&profile).await;
            }
        }
    }

    /// Takes the interface `name` away: its profile, and for a bridge the ones that make
    /// interfaces members of it. NetworkManager takes the interface itself down when its
    /// profile goes.
    pub(super) async fn delete(&self, name: &str, kind: Kind) -> Result<(), String> {
        if !valid_name(name) {
            return Err(refusal_text(Refusal::BadName));
        }
        let saved = self.saved().await;
        let mut found: Vec<(&str, Option<&str>)> = saved
            .virtuals
            .iter()
            .filter(|p| p.interface == name && p.kind == kind)
            .map(|p| (p.path.as_str(), p.uuid.as_deref()))
            .collect();
        if found.is_empty() {
            return Err(t!("not_found", name = name).into_owned());
        }
        if kind == Kind::Bridge {
            // The bridge goes first, so no traffic is left on it while its members are freed.
            found.extend(
                saved
                    .members
                    .iter()
                    .filter(|m| m.master == name)
                    .map(|m| (m.path.as_str(), m.uuid.as_deref())),
            );
        }
        for (path, uuid) in found {
            self.delete_pinned(path, uuid).await?;
        }
        Ok(())
    }
}
