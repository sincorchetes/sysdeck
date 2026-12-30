//! The steps, in order, and what is checked between them. It never returns but to say why the
//! session was not started: on success the process is replaced by the session.

use std::{convert::Infallible, path::Path};

use crate::{Account, Error, Ids, Request, System, journal};

/// Starts the session of `request.user`, or says why it did not.
pub fn run(system: &mut impl System, request: &Request) -> Error {
    match start(system, request) {
        Err(error) => error,
        Ok(never) => match never {},
    }
}

fn start(system: &mut impl System, request: &Request) -> Result<Infallible, Error> {
    if system.effective_uid() != 0 {
        return Err(Error::NotRoot);
    }
    check_descriptors(system)?;
    let account = system
        .account(&request.user)
        .map_err(Error::step("looking up the user"))?
        .ok_or(Error::UnknownUser)?;
    // Refused before anything is changed, and not a setting: nobody logs in as root (D4).
    if account.uid == 0 {
        return Err(Error::Refused("nobody logs in as uid 0"));
    }

    let parent = system.parent();
    drop_privileges(system, &account)?;

    // After the drop: changing the ids clears this signal. And the worker may be gone already, so
    // it is looked at again once the signal is set.
    system
        .die_with_parent()
        .map_err(Error::step("asking for a signal when the worker dies"))?;
    if system.parent() != parent {
        return Err(Error::ParentGone);
    }
    system
        .new_session()
        .map_err(Error::step("starting a session"))?;
    enter_home(system, &account)?;
    // Looked at again after the lookups of the user and the groups: a module of NSS that left a
    // descriptor open across exec, as root, would give it to the session (audit of 2026-12-30,
    // S-14). One that is closed on exec does not reach it, and is let be (sssd and nscd keep one).
    if let Some(descriptor) = system
        .inherited_descriptors()
        .map_err(Error::step("listing the descriptors that exec keeps"))?
        .into_iter()
        .find(|&descriptor| descriptor > 2)
    {
        return Err(Error::InheritedDescriptor(descriptor));
    }
    // Opened as the user, so that the journal has the lines of the session as theirs. The output
    // this program was given is that of the login manager, where the logins are audited: a
    // session with no stream of its own is not started, and never writes there.
    let output = system
        .journal_stream(&journal::identifier(&request.program))
        .map_err(Error::step(
            "opening a stream of the journal for the session",
        ))?;
    Err(Error::Exec(system.exec(request, output)))
}

/// Only the three standard descriptors may be open. A descriptor that the worker left open would
/// be in the session of the user, with whatever it points to.
fn check_descriptors(system: &mut impl System) -> Result<(), Error> {
    let open = system
        .open_descriptors()
        .map_err(Error::step("listing the open descriptors"))?;
    match open.into_iter().find(|&descriptor| descriptor > 2) {
        Some(descriptor) => Err(Error::InheritedDescriptor(descriptor)),
        None => Ok(()),
    }
}

/// The groups, then the group, then the user: the user last, because afterwards the process is no
/// longer allowed to change the other two. Then every step is **checked**, not trusted.
fn drop_privileges(system: &mut impl System, account: &Account) -> Result<(), Error> {
    system
        .set_groups(&account.groups)
        .map_err(Error::step("setgroups"))?;
    system.set_gid(account.gid).map_err(Error::step("setgid"))?;
    system.set_uid(account.uid).map_err(Error::step("setuid"))?;
    verify(system, account)
}

fn verify(system: &mut impl System, account: &Account) -> Result<(), Error> {
    let uids = system.uids().map_err(Error::step("reading the user ids"))?;
    let gids = system
        .gids()
        .map_err(Error::step("reading the group ids"))?;
    if uids != Ids::all(account.uid) || gids != Ids::all(account.gid) {
        return Err(Error::StillPrivileged(
            "the real, effective and saved ids are not all the user's",
        ));
    }
    let have = sorted(system.groups().map_err(Error::step("reading the groups"))?);
    if have != sorted(account.groups.clone()) {
        return Err(Error::StillPrivileged(
            "the groups are not exactly the user's",
        ));
    }
    if system.can_become_root_again() {
        return Err(Error::StillPrivileged("it can become root again"));
    }
    Ok(())
}

fn sorted(mut ids: Vec<u32>) -> Vec<u32> {
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// A home that is not there, or cannot be reached, is not a reason to keep the user out.
fn enter_home(system: &mut impl System, account: &Account) -> Result<(), Error> {
    if system.change_directory(&account.home).is_err() {
        system
            .change_directory(Path::new("/"))
            .map_err(Error::step("changing the directory"))?;
    }
    Ok(())
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
