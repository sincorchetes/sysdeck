//! Whether a grant is on. It is on if its rules are where `systemd-tmpfiles` reads them. It is
//! also on, "from before", if they are not there and the group of the service still holds one of
//! the paths: a package before this one gave every grant at install, and an upgrade takes nothing
//! away by itself. That is told by looking at the paths themselves.

use crate::{Error, Grant, Layout, files::Root, groups::gid_of, load, paths::existing};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Off,
    On,
    /// Given at install by an older package, or left by a `disable` that could not finish.
    FromBefore,
}

impl State {
    pub const fn words(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::FromBefore => "on, from before",
        }
    }
}

/// Changes nothing, and needs no more than to read.
pub fn state(layout: &Layout, grant: Grant) -> Result<State, Error> {
    let root = Root::open(&layout.root).map_err(Error::at(&layout.root))?;
    let source = load::source(&root, layout, grant)?;
    let applied = layout.tmpfiles.join(Layout::applied_name(grant));
    if root.meta(&applied).map_err(Error::at(&applied))?.is_some() {
        return Ok(State::On);
    }
    let groups = load::groups(&root)?;
    for rule in &source.rules {
        let Some(gid) = rule.grantee().and_then(|group| gid_of(&groups, group)) else {
            continue;
        };
        if existing(&root, rule)?
            .iter()
            .any(|(_, meta)| meta.gid == gid)
        {
            return Ok(State::FromBefore);
        }
    }
    Ok(State::Off)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_its_words() {
        assert_eq!(State::Off.words(), "off");
        assert_eq!(State::On.words(), "on");
        assert_eq!(State::FromBefore.words(), "on, from before");
    }
}
