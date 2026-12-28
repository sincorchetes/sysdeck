//! Taking a grant away: the rules are removed from where `systemd-tmpfiles` reads them, and every
//! path they gave goes back to how it was written down. A path with no record that the group of the
//! grant holds (a file the service made since, or a grant given at install by an older package)
//! goes back to root's group and loses the group's right to write.

use std::path::Path;

use crate::{
    Error, Grant, Layout,
    files::{Kind, Meta, Root},
    groups::gid_of,
    load,
    paths::existing,
    record::{Before, Record},
    rules::Rule,
};

/// What `disable` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disabled {
    /// The rules were where `systemd-tmpfiles` reads them.
    pub was_on: bool,
    /// Paths put back as they were written down.
    pub restored: usize,
    /// Paths with no record, taken back to root's group with no right to write for the group.
    pub taken_back: usize,
    /// Paths that could not be put back: a link, something that is not a file or a folder, or an
    /// error. The record is kept while there is one.
    pub skipped: Vec<String>,
}

pub fn disable(layout: &Layout, grant: Grant) -> Result<Disabled, Error> {
    let (root, _turn) = load::begin(layout)?;
    let source = load::source(&root, layout, grant)?;
    let groups = load::groups(&root)?;
    let record = load::record(&root, layout, grant)?;
    take_away(&root, layout, grant, &source.rules, &record, &groups)
}

pub(crate) fn take_away(
    root: &Root,
    layout: &Layout,
    grant: Grant,
    rules: &[Rule],
    record: &Record,
    groups: &str,
) -> Result<Disabled, Error> {
    let name = Layout::applied_name(grant);
    // First, so that a boot in the middle of this does not give again what is being taken away.
    let was_on = root
        .remove(&layout.tmpfiles, &name)
        .map_err(Error::at(layout.tmpfiles.join(&name)))?;
    let mut done = Disabled {
        was_on,
        ..Disabled::default()
    };
    for rule in rules {
        let Some(group) = rule.grantee() else {
            continue;
        };
        let grantee = gid_of(groups, group);
        for (path, meta) in existing(root, rule)? {
            let before = record.get(&path);
            if target(meta, before, grantee, layout.root_gid).is_none() {
                continue;
            }
            match put_back(root, &path, before, grantee, layout.root_gid) {
                Ok(Some(true)) => done.restored = done.restored.saturating_add(1),
                Ok(Some(false)) => done.taken_back = done.taken_back.saturating_add(1),
                Ok(None) => {}
                Err(()) => done.skipped.push(path),
            }
        }
    }
    if done.skipped.is_empty() {
        let name = Layout::record_name(grant);
        root.remove(&layout.state, &name)
            .map_err(Error::at(layout.state.join(&name)))?;
    }
    Ok(done)
}

/// The owner (or none, to leave it), the group and the mode a path is to have again, or nothing
/// if there is nothing to undo: what was written down, or else, for a path that the group of the
/// grant holds, root's group and no right to write for the group.
fn target(
    meta: Meta,
    before: Option<Before>,
    grantee: Option<u32>,
    root_gid: u32,
) -> Option<(Option<u32>, u32, u32)> {
    match before {
        Some(Before { uid, gid, mode }) => Some((Some(uid), gid, mode)),
        None if Some(meta.gid) == grantee => Some((None, root_gid, meta.mode & !0o020)),
        None => None,
    }
}

/// Opens the path and changes what was opened, as that is now: `Some(true)` if it went back to
/// its record, `Some(false)` if it was taken back with none, `None` if what was opened has nothing
/// to undo any more.
fn put_back(
    root: &Root,
    path: &str,
    before: Option<Before>,
    grantee: Option<u32>,
    root_gid: u32,
) -> Result<Option<bool>, ()> {
    let precheck = root.meta(Path::new(path)).map_err(drop)?.ok_or(())?;
    if precheck.kind == Kind::Other {
        return Err(());
    }
    let held = root.hold(Path::new(path)).map_err(drop)?;
    if held.meta.kind == Kind::Other {
        return Err(());
    }
    let Some((uid, gid, mode)) = target(held.meta, before, grantee, root_gid) else {
        return Ok(None);
    };
    held.set(uid, gid, mode).map_err(drop)?;
    Ok(Some(before.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(gid: u32, mode: u32) -> Meta {
        Meta {
            uid: 7,
            gid,
            mode,
            kind: Kind::File,
        }
    }

    #[test]
    fn what_was_written_down_is_what_goes_back_whoever_holds_the_path_now() {
        let before = Before {
            uid: 0,
            gid: 42,
            mode: 0o640,
        };
        for gid in [0, 42, 978] {
            assert_eq!(
                target(meta(gid, 0o660), Some(before), Some(978), 0),
                Some((Some(0), 42, 0o640))
            );
            assert_eq!(
                target(meta(gid, 0o660), Some(before), None, 0),
                Some((Some(0), 42, 0o640))
            );
        }
    }

    #[test]
    fn with_no_record_only_what_the_group_of_the_grant_holds_is_taken_back() {
        assert_eq!(
            target(meta(978, 0o664), None, Some(978), 0),
            Some((None, 0, 0o644))
        );
        assert_eq!(
            target(meta(978, 0o1775), None, Some(978), 5),
            Some((None, 5, 0o1755))
        );
        assert_eq!(
            target(meta(978, 0o600), None, Some(978), 0),
            Some((None, 0, 0o600))
        );
        assert_eq!(target(meta(0, 0o664), None, Some(978), 0), None);
        assert_eq!(target(meta(977, 0o664), None, Some(978), 0), None);
        assert_eq!(target(meta(978, 0o664), None, None, 0), None);
        assert_eq!(target(meta(0, 0o664), None, None, 0), None);
    }
}
