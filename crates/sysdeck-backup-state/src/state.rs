//! What is remembered of a volume.

use crate::{error::StateError, outcome::Outcome};

/// The times are unix seconds. `since` is when the volume was first seen, so that a volume that has
/// never been copied can be late too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VolumeState {
    /// The last copy that ended well.
    pub ok: Option<u64>,
    /// The last run that failed.
    pub failed: Option<u64>,
    /// The last attempt, of any kind, and how it ended.
    pub last: Option<(u64, Outcome)>,
    pub since: Option<u64>,
}

fn time(value: Option<u64>) -> String {
    value.map_or_else(|| "-".to_owned(), |t| t.to_string())
}

fn parse_time(text: &str) -> Result<Option<u64>, StateError> {
    if text == "-" {
        return Ok(None);
    }
    let plain = !text.is_empty()
        && text.len() <= 20
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    plain
        .then(|| text.parse().ok())
        .flatten()
        .map(Some)
        .ok_or(StateError::Malformed("a time is plain digits or -"))
}

impl VolumeState {
    /// What an attempt that ended `outcome` at `now` leaves: a copy that ended well is the last good
    /// one, a failure, and a destination that is another repository, are remembered apart (they hold the retry back), and a skip only says that it was
    /// tried. **The first time is when the volume is first seen.**
    pub fn after(self, now: u64, outcome: Outcome) -> Self {
        Self {
            ok: if outcome == Outcome::Done {
                Some(now)
            } else {
                self.ok
            },
            failed: if matches!(outcome, Outcome::Failed | Outcome::Wrong) {
                Some(now)
            } else {
                self.failed
            },
            last: Some((now, outcome)),
            since: self.since.or(Some(now)),
        }
    }

    /// One line, with a fixed order of fields.
    pub fn encode(&self) -> String {
        let (at, how) = self.last.map_or(("-".to_owned(), "-"), |(at, how)| {
            (at.to_string(), how.word())
        });
        format!(
            "state since={} ok={} failed={} last={at} outcome={how}\n",
            time(self.since),
            time(self.ok),
            time(self.failed)
        )
    }

    /// Exactly what `encode` makes: one line, one space between the words, nothing after it.
    pub fn decode(text: &str) -> Result<Self, StateError> {
        let bad = StateError::Malformed("not a record of the state of a volume");
        let line = text
            .strip_suffix('\n')
            .filter(|l| !l.contains('\n'))
            .ok_or(bad)?;
        let mut words = line.split(' ');
        words.next().filter(|w| *w == "state").ok_or(bad)?;
        let mut field = |name: &str| -> Result<&str, StateError> {
            words
                .next()
                .and_then(|w| w.strip_prefix(name))
                .and_then(|w| w.strip_prefix('='))
                .ok_or(bad)
        };
        let (since, ok, failed) = (field("since")?, field("ok")?, field("failed")?);
        let (at, how) = (field("last")?, field("outcome")?);
        if words.next().is_some() {
            return Err(bad);
        }
        let last = match (parse_time(at)?, how) {
            (None, "-") => None,
            (Some(at), how) => Some((at, Outcome::parse(how)?)),
            (None, _) => return Err(bad),
        };
        Ok(Self {
            ok: parse_time(ok)?,
            failed: parse_time(failed)?,
            last,
            since: parse_time(since)?,
        })
    }
}
