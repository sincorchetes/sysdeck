//! The user under the cursor, as the lines of a NixOS configuration (`users.users.<name>`).
//! sysdeck writes none of it; the user reads it and copies it where their configuration is.
//!
//! The password is not written: AccountsService does not give it, and a hash does not belong in a
//! file that is read and copied. The shell is not either, since the configuration names it as a
//! package.

use sysdeck_core::nix::{Config, Value};

use crate::model::{Snapshot, User};

/// The configuration for `user`, or `None` on a machine that is not declarative.
pub fn config(snapshot: &Snapshot, user: &User, declarative: bool) -> Option<String> {
    if !declarative {
        return None;
    }
    let mut config = Config::default();
    config.comment("A user made in the Users panel. It lasts while users.mutableUsers is true,");
    config.comment("which is the default; with it false, only what is declared here stays.");
    let mut set = vec![("isNormalUser".to_owned(), Value::Bool(true))];
    if !user.full_name.is_empty() {
        set.push(("description".into(), Value::Text(user.full_name.clone())));
    }
    let extra: Vec<Value> = snapshot
        .groups_of(user)
        .iter()
        // The main group is the one the user is made with, so it is not an extra one.
        .filter(|g| Some(g.gid) != user.gid)
        .map(|g| Value::Text(g.name.clone()))
        .collect();
    if !extra.is_empty() {
        set.push(("extraGroups".into(), Value::List(extra)));
    }
    config.set_in(&["users", "users", &user.name], Value::Attrs(set));
    Some(config.render())
}

#[cfg(test)]
mod tests;
