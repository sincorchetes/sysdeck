//! Reading the virtual interfaces and what they can be made of.

use super::*;
use crate::model::Base;

/// A virtual interface read, with the paths of what it is made of.
struct Read {
    link: Link,
    members: Vec<String>,
    parent: String,
}

impl NetworkManager {
    pub(super) async fn read(&self) -> zbus::Result<Snapshot> {
        let manager = self.proxy(ROOT, MANAGER).await?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
        let (mut reads, mut candidates, mut in_use) = (Vec::new(), Vec::new(), HashSet::new());
        for path in devices.iter().take(MAX_DEVICES) {
            // A device can vanish between the list and the reading of it.
            let Ok(device) = self.all(path.as_str(), DEVICE).await else {
                continue;
            };
            if let Some(candidate) = parse::candidate(path.as_str(), &device) {
                if candidate.base != Base::Wired
                    && let Ok(own) = self.all(path.as_str(), interface_of(candidate.base)).await
                {
                    in_use.extend(parse::slaves(&own));
                }
                candidates.push(candidate);
            }
            if let Ok(Some(read)) = self.virtual_link(path.as_str(), &device).await {
                reads.push(read);
            }
        }
        // A bridge past those shown still holds its members (`in_use.rs`).
        let beyond = devices.get(MAX_DEVICES..).unwrap_or_default();
        in_use.extend(self.members_in(beyond).await);
        for candidate in &mut candidates {
            candidate.taken = in_use.contains(&candidate.member.path);
        }
        let names: HashMap<&str, &str> = candidates
            .iter()
            .map(|c| (c.member.path.as_str(), c.member.name.as_str()))
            .collect();
        let live: Vec<Link> = reads
            .into_iter()
            .map(|read| resolve(read, &names))
            .collect();
        let saved = self.saved().await;
        Ok(Snapshot {
            links: arrange(saved.attach(live)),
            candidates,
        })
    }

    /// The bridge or VLAN at `path`, if it is one, with the paths of what it is made of.
    async fn virtual_link(&self, path: &str, device: &Properties) -> zbus::Result<Option<Read>> {
        let Some(kind) = parse::kind(device) else {
            return Ok(None);
        };
        let specific = match kind {
            Kind::Bridge => self.all(path, BRIDGE).await?,
            Kind::Vlan => self.all(path, VLAN).await?,
            Kind::Gre | Kind::Ipip => self.all(path, IP_TUNNEL).await?,
            Kind::Vxlan => self.all(path, VXLAN).await?,
            // The device a PPPoE connection makes has nothing of its own to say.
            Kind::Pppoe => Properties::new(),
        };
        let Some(mut link) = parse::link(path, device, &specific) else {
            return Ok(None);
        };
        if let Some(config) = self.ip_config(device, "Ip4Config", IP4_CONFIG).await {
            let found = sysdeck_core::ip_state::ipv4(&config, crate::model::MAX_ADDRESSES);
            (link.addresses, link.gateway, link.dns) = (found.addresses, found.gateway, found.dns);
        }
        if let Some(config) = self.ip_config(device, "Ip6Config", IP6_CONFIG).await {
            let found = sysdeck_core::ip_state::ipv6(&config, crate::model::MAX_ADDRESSES);
            (link.addresses6, link.gateway6, link.dns6) =
                (found.addresses, found.gateway, found.dns);
        }
        link.profile = self.active_profile(device).await;
        Ok(Some(Read {
            members: parse::slaves(&specific),
            parent: parse::path(&specific, "Parent"),
            link,
        }))
    }

    /// The profile the interface is connected with, if it is connected: the device of a
    /// PPPoE connection (`ppp0`) is not named like its profile, so it is found this way.
    async fn active_profile(&self, device: &Properties) -> Option<String> {
        let active = parse::path(device, "ActiveConnection");
        if active.is_empty() || active == "/" {
            return None;
        }
        let properties = self.all(&active, ACTIVE).await.ok()?;
        Some(parse::path(&properties, "Connection")).filter(|p| !p.is_empty() && p != "/")
    }
    /// The IP configuration an interface points to, if it has one and it can be read.
    async fn ip_config(
        &self,
        device: &Properties,
        property: &str,
        interface: &str,
    ) -> Option<Properties> {
        let path = parse::ip_config_path(device, property);
        if path.is_empty() {
            return None;
        }
        self.all(&path, interface).await.ok()
    }
}

/// Which interface of a device lists its members.
fn interface_of(base: Base) -> &'static str {
    match base {
        Base::Bridge => BRIDGE,
        _ => BOND,
    }
}

/// The names of what a virtual interface is made of, from their paths.
fn resolve(read: Read, names: &HashMap<&str, &str>) -> Link {
    let mut link = read.link;
    link.members = read
        .members
        .iter()
        .filter_map(|path| names.get(path.as_str()).map(|name| (*name).to_owned()))
        .collect();
    link.parent = names
        .get(read.parent.as_str())
        .map(|name| (*name).to_owned());
    link
}
