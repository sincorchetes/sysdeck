//! What a restore says while it goes: `PROGRESS files=<n> bytes=<n>`, one line, as often as the class
//! decides (at most once a second), before the reply that ends the restore. Two counts and no text, so
//! there is nothing in it to be believed except two numbers.

use crate::{
    error::WireError,
    fields::{self, Line},
};

/// What is whole on the disk so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub files: u64,
    pub bytes: u64,
}

const VERB: &str = "PROGRESS";

pub fn encode_progress(progress: &Progress) -> String {
    format!("{VERB} files={} bytes={}\n", progress.files, progress.bytes)
}

/// `text` has no end of line. `None` if it is not a line of progress at all (it is the reply).
pub fn decode_progress(text: &str) -> Option<Result<Progress, WireError>> {
    let rest = text.strip_prefix(VERB)?;
    if !rest.is_empty() && !rest.starts_with(' ') {
        return None;
    }
    Some(read(text))
}

fn read(text: &str) -> Result<Progress, WireError> {
    let mut line = Line::parse(text)?;
    let files = fields::number(line.take("files")?)?;
    let bytes = fields::number(line.take("bytes")?)?;
    line.end()?;
    Ok(Progress { files, bytes })
}
