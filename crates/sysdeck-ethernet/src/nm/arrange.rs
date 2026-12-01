//! Putting the links together: which are in a bond, which bonds are saved but not active,
//! and the profile of each.

use std::collections::HashMap;

use crate::model::{
    Link, LinkKind, MAX_LINKS, Profile, ProfileKind, master_of, mode_of, profile_for,
};

/// The links with what ties them together: the members of each bond, the bond of each
/// member, the mode of a bond, and the profile of each interface.
pub(super) fn bonded(found: Vec<(Link, Vec<String>)>, profiles: &[Profile]) -> Vec<Link> {
    let names: HashMap<String, String> = found
        .iter()
        .map(|(link, _)| (link.path.clone(), link.name.clone()))
        .collect();
    let mut links: Vec<Link> = found
        .into_iter()
        .map(|(mut link, slaves)| {
            link.members = slaves
                .iter()
                .filter_map(|p| names.get(p).cloned())
                .collect();
            link.profile = profile_for(&link.name, link.kind, profiles);
            link.master = master_of(&link.name, profiles);
            link.bond_mode = mode_of(&link.name, profiles).filter(|_| link.kind == LinkKind::Bond);
            link
        })
        .collect();
    let members: Vec<(String, String)> = links
        .iter()
        .flat_map(|bond| bond.members.iter().map(|m| (m.clone(), bond.name.clone())))
        .collect();
    for link in &mut links {
        if let Some((_, bond)) = members.iter().find(|(member, _)| *member == link.name) {
            link.master = Some(bond.clone());
        }
    }
    links
}

/// The bonds that are saved and have no device yet, as links, so they can be brought up or
/// deleted. NetworkManager makes the device of a bond when it is activated.
pub(super) fn saved_bonds(links: &[Link], profiles: &[Profile]) -> Vec<Link> {
    profiles
        .iter()
        .filter(|p| p.kind == ProfileKind::Bond)
        .filter_map(|bond| Some((bond, bond.interface.as_ref()?)))
        .filter(|(_, name)| !links.iter().any(|link| &link.name == *name))
        .map(|(bond, name)| {
            let members = profiles
                .iter()
                .filter(|p| p.kind == ProfileKind::Wired && p.master.as_ref() == Some(name))
                .filter_map(|p| p.interface.clone())
                .take(MAX_LINKS)
                .collect();
            Link::saved_bond(name, bond, members)
        })
        .collect()
}

pub(super) fn with_saved_bonds(mut links: Vec<Link>, profiles: &[Profile]) -> Vec<Link> {
    let saved = saved_bonds(&links, profiles);
    links.extend(saved);
    links
}

#[cfg(test)]
mod tests;
