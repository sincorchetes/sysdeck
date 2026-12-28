//! What a run reads before it changes anything: the rules of the grant, the record of how things
//! were, and the groups of the machine. The rules and the record are believed only if they are
//! their owner's alone.

use std::path::Path;

use sysdeck_turn::Turn;

use crate::{
    Error, Grant, Layout,
    files::{Meta, Root},
    groups,
    record::{self, Record},
    rules::{self, Rule},
};

/// The rules of a grant, and the bytes they were read from: what is copied is what was read.
pub struct Source {
    pub bytes: Vec<u8>,
    pub rules: Vec<Rule>,
}

/// Everything under the root of the layout, and the turn of this run: two runs of the tool do not
/// read and write the same record at once.
pub fn begin(layout: &Layout) -> Result<(Root, Turn), Error> {
    let root = Root::open(&layout.root).map_err(Error::at(&layout.root))?;
    root.folder(&layout.state, Some(0o700))
        .map_err(Error::at(&layout.state))?;
    let lock = layout.outside(&layout.state).join("lock");
    let turn = Turn::take(&lock).map_err(Error::at(lock))?;
    Ok((root, turn))
}

fn trusted(meta: Meta, layout: &Layout) -> bool {
    meta.uid == layout.owner && meta.mode & 0o022 == 0
}

pub fn source(root: &Root, layout: &Layout, grant: Grant) -> Result<Source, Error> {
    let file = layout.source(grant);
    let (bytes, meta) = root
        .read(&file, rules::MOST_BYTES)
        .map_err(Error::at(&file))?;
    if !trusted(meta, layout) {
        return Err(Error::Untrusted(file));
    }
    let fault = |fault| Error::Rules {
        file: file.clone(),
        fault,
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| fault(rules::Fault::Shape(0)))?;
    let rules = rules::parse(text).map_err(fault)?;
    Ok(Source { bytes, rules })
}

/// The record of a grant, or an empty one if there is none.
pub fn record(root: &Root, layout: &Layout, grant: Grant) -> Result<Record, Error> {
    let file = layout.state.join(Layout::record_name(grant));
    let (bytes, meta) = match root.read(&file, record::MOST_BYTES) {
        Ok(read) => read,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Record::default());
        }
        Err(error) => return Err(Error::at(file)(error)),
    };
    if !trusted(meta, layout) {
        return Err(Error::Untrusted(file));
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| "it is not text");
    text.and_then(Record::parse)
        .map_err(|why| Error::Record(file, why))
}

/// The text of `/etc/group`.
pub fn groups(root: &Root) -> Result<String, Error> {
    let file = Path::new("/etc/group");
    let (bytes, _) = root
        .read(file, groups::MOST_BYTES)
        .map_err(Error::at(file))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
