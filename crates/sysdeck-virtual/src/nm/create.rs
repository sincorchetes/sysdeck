//! Making a bridge or a VLAN and taking it away: the profile of the interface, the profile
//! that makes each interface a member of a bridge, and bringing them up.

use rust_i18n::t;

use super::{
    profiles::{NewProfile, Section},
    *,
};
use crate::{
    make::{self, Refusal, valid_name},
    model::{Member, Secret, clean},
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
        let mut found: Vec<&str> = saved
            .virtuals
            .iter()
            .filter(|p| p.interface == name && p.kind == kind)
            .map(|p| p.path.as_str())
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
                    .map(|m| m.path.as_str()),
            );
        }
        for path in found {
            self.delete_profile(path).await?;
        }
        Ok(())
    }
}

fn text(value: &str) -> Variant<'static> {
    Variant::from(value.to_owned())
}

/// The bridge itself: its name and the default of taking an address from the network, as a
/// new connection to an interface does.
fn bridge_profile(name: &str, stp: bool) -> NewProfile {
    let name = clean(name);
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("bridge")),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("bridge", Section::from([("stp", Variant::from(stp))])),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// What makes the interface `member` a member of the bridge `master`.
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
                ("slave-type", text("bridge")),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        ("802-3-ethernet", Section::new()),
    ])
}

/// A VLAN: its name, the interface it is on (by name) and its id. The headers are
/// reordered as the kernel does by default.
fn vlan_profile(name: &str, parent: &str, id: u32) -> NewProfile {
    let (name, parent) = (clean(name), clean(parent));
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("vlan")),
                ("interface-name", text(&name)),
                ("autoconnect", Variant::from(true)),
            ]),
        ),
        (
            "vlan",
            Section::from([
                ("parent", text(&parent)),
                ("id", Variant::from(id)),
                ("flags", Variant::from(1_u32)),
            ]),
        ),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}

/// A PPPoE connection: its name, the interface it goes over (by name) and who it logs in as.
/// The password is kept in the profile (flags 0), so nothing has to ask for it each time.
fn pppoe_profile(
    name: &str,
    parent: &str,
    user: &str,
    password: Option<&Secret>,
    service: &str,
) -> NewProfile {
    let (name, parent) = (clean(name), clean(parent));
    let mut pppoe = Section::from([("parent", text(&parent)), ("username", text(user))]);
    if let Some(password) = password.filter(|p| !p.expose().is_empty()) {
        pppoe.insert("password", text(password.expose()));
        pppoe.insert("password-flags", Variant::from(0_u32));
    }
    if !service.is_empty() {
        pppoe.insert("service", text(service));
    }
    NewProfile::from([
        (
            "connection",
            Section::from([
                ("id", text(&name)),
                ("type", text("pppoe")),
                ("autoconnect", Variant::from(false)),
            ]),
        ),
        ("pppoe", pppoe),
        ("802-3-ethernet", Section::new()),
        ("ipv4", Section::from([("method", text("auto"))])),
        ("ipv6", Section::from([("method", text("auto"))])),
    ])
}
