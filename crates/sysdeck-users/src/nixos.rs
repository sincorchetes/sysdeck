//! A user as the lines of a NixOS configuration (`users.users.<name>`). sysdeck writes none of
//! it; the user reads it and copies it where their configuration is. **On NixOS this is how a
//! user is made**: the accounts are declared in `configuration.nix`, so the panel does not create
//! or delete them there, it only suggests these lines.
//!
//! The password is not written: AccountsService does not give it, and a hash does not belong in a
//! file that is read and copied. The shell is not either, since the configuration names it as a
//! package.

use sysdeck_core::{
    group_file::changeable,
    nix::{Config, Value},
};

use crate::model::{Group, Snapshot, User};

/// The configuration for `user` as they are now, or `None` on a machine that is not declarative.
pub fn config(snapshot: &Snapshot, user: &User, declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let extra: Vec<String> = snapshot
        .groups_of(user)
        .iter()
        // The main group is the one the user is made with, so it is not an extra one.
        .filter(|g| Some(g.gid) != user.gid)
        .map(|g| g.name.clone())
        .collect();
    Some(render(
        "This user as they are now. Declare it in configuration.nix and rebuild to keep it.",
        &user.name,
        &user.full_name,
        extra,
    ))
}

/// The configuration for `group` as it is now, when it is one that may be managed here.
pub fn group_config(group: &Group, declarative: bool) -> Option<String> {
    if !declarative || !changeable(&group.name, group.gid) {
        return None;
    }
    Some(render_group(
        "This group as it is now. Declare it in configuration.nix and rebuild to keep it.",
        &group.name,
        &group.members,
    ))
}

/// The lines for a user that does not exist yet, which an administrator puts in their
/// configuration: what the form of a new user asked for.
pub fn suggestion(name: &str, full_name: &str, admin: bool) -> String {
    let groups = if admin {
        vec!["wheel".to_owned()]
    } else {
        vec![]
    };
    render(
        "A new user. Add it to configuration.nix and rebuild to make it.",
        name,
        full_name,
        groups,
    )
}

/// The lines for a new group or changed group memberships on NixOS.
pub fn group_suggestion(name: &str, members: &[String]) -> String {
    render_group(
        "A group and its members. Add it to configuration.nix and rebuild to apply it.",
        name,
        members,
    )
}

fn render_group(comment: &str, name: &str, members: &[String]) -> String {
    let mut config = Config::default();
    config.comment(comment);
    let mut set = Vec::new();
    if !members.is_empty() {
        let items = members.iter().cloned().map(Value::Text).collect();
        set.push(("members".to_owned(), Value::List(items)));
    }
    config.set_in(&["users", "groups", name], Value::Attrs(set));
    config.render()
}

fn render(comment: &str, name: &str, full_name: &str, extra_groups: Vec<String>) -> String {
    let mut config = Config::default();
    config.comment(comment);
    config.comment("The password is not written: set it with `passwd` or `hashedPasswordFile`.");
    let mut set = vec![("isNormalUser".to_owned(), Value::Bool(true))];
    if !full_name.is_empty() {
        set.push(("description".into(), Value::Text(full_name.to_owned())));
    }
    if !extra_groups.is_empty() {
        let groups = extra_groups.into_iter().map(Value::Text).collect();
        set.push(("extraGroups".into(), Value::List(groups)));
    }
    config.set_in(&["users", "users", name], Value::Attrs(set));
    config.render()
}

#[cfg(test)]
mod tests;
