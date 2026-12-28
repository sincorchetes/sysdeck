//! Giving a grant: how things are is written down, the rules are copied where `systemd-tmpfiles`
//! reads them at every boot, and it is told to apply them now. If it does not, the grant is taken
//! away again, so that a grant is on or off and never half given.

use crate::{
    Error, Grant, Layout, MOST_PATHS, Tmpfiles,
    disable::take_away,
    files::{Kind, Root},
    groups::gid_of,
    load,
    paths::existing,
    record::{Before, Record},
    rules::Rule,
};

/// What `enable` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enabled {
    /// The paths that were written down by this run, as they were.
    pub recorded: usize,
}

pub fn enable(
    layout: &Layout,
    grant: Grant,
    tmpfiles: &mut dyn Tmpfiles,
) -> Result<Enabled, Error> {
    let (root, _turn) = load::begin(layout)?;
    let source = load::source(&root, layout, grant)?;
    let groups = load::groups(&root)?;
    let mut record = load::record(&root, layout, grant)?;
    // Before anything is written: a folder that cannot be had stops it here.
    root.folder(&layout.tmpfiles, Some(0o755))
        .map_err(Error::at(&layout.tmpfiles))?;
    let recorded = write_down(&root, &source.rules, &groups, &mut record)?;

    let text = record.render();
    let name = Layout::record_name(grant);
    root.write(&layout.state, &name, text.as_bytes(), 0o600, Some(0o700))
        .map_err(Error::at(layout.state.join(&name)))?;
    let name = Layout::applied_name(grant);
    let applied = layout.tmpfiles.join(&name);
    root.write(&layout.tmpfiles, &name, &source.bytes, 0o644, Some(0o755))
        .map_err(Error::at(&applied))?;

    if let Err(why) = tmpfiles.create(&layout.outside(&applied)) {
        let undone = take_away(&root, layout, grant, &source.rules, &record, &groups)
            .is_ok_and(|taken| taken.skipped.is_empty());
        return Err(Error::NotApplied { why, undone });
    }
    Ok(Enabled { recorded })
}

/// Adds to the record every path that the rules give away and that the group of the grant does not
/// hold yet. A path it holds already was given before (by an earlier run, or by a package that
/// gave at install), and how it is now is not how it was. Says how many were added.
fn write_down(
    root: &Root,
    rules: &[Rule],
    groups: &str,
    record: &mut Record,
) -> Result<usize, Error> {
    let already = record.len();
    for rule in rules {
        let Some(group) = rule.grantee() else {
            continue;
        };
        let gid = gid_of(groups, group).ok_or_else(|| Error::NoGroup(group.to_owned()))?;
        for (path, meta) in existing(root, rule)? {
            if meta.kind == Kind::Other {
                return Err(Error::Link(path.into()));
            }
            if meta.gid != gid {
                record.add(&path, Before::of(meta));
            }
        }
        if record.len() > MOST_PATHS {
            return Err(Error::TooMany(rule.path.clone().into()));
        }
    }
    Ok(record.len().saturating_sub(already))
}
