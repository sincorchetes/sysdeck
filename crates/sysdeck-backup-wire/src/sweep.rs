//! The other line that the socket of the runs takes: `sweep`, which asks the driver to take what
//! runs that were killed left. The front service has no way to the classes (its user is not in
//! their group), so the sweep that a person asks for is made by the driver, which is the one that
//! may ask them. It is answered `SWEPT <counts>` or `ERR failed`.
//!
//! The counts are words, numbers and `=` and nothing else: the front service gives them to whoever
//! asked on the bus, so what cannot be counts is not a reply.

use crate::{CycleRequest, error::WireError, fields::MAX_LINE};

const REQUEST: &str = "sweep";
const DONE: &str = "SWEPT ";
const FAILED: &str = "ERR failed";
/// The counts that fit in a line after `SWEPT `.
const MOST_COUNTS: usize = MAX_LINE - DONE.len();

/// What is asked on the socket of the runs: a run, or a sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CycleAsk {
    Run(CycleRequest),
    Sweep,
}

impl CycleAsk {
    pub fn encode(&self) -> String {
        match self {
            Self::Run(request) => request.encode(),
            Self::Sweep => format!("{REQUEST}\n"),
        }
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        if text == REQUEST {
            Ok(Self::Sweep)
        } else {
            CycleRequest::decode(text).map(Self::Run)
        }
    }
}

/// What a sweep did, in one line: lower case letters, digits, `=` and single spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counts(String);

impl Counts {
    /// `None` for what is not a line of counts, or would not fit in a line of the protocol.
    pub fn new(text: &str) -> Option<Self> {
        let token = |token: &str| {
            !token.is_empty()
                && token
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'=')
        };
        (text.len() <= MOST_COUNTS && text.split(' ').all(token)).then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the driver answers to `sweep`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Swept {
    Did(Counts),
    Failed,
}

impl Swept {
    pub fn encode(&self) -> String {
        match self {
            Self::Did(counts) => format!("{DONE}{}\n", counts.as_str()),
            Self::Failed => format!("{FAILED}\n"),
        }
    }

    /// `text` has no end of line.
    pub fn decode(text: &str) -> Result<Self, WireError> {
        if text == FAILED {
            return Ok(Self::Failed);
        }
        text.strip_prefix(DONE)
            .and_then(Counts::new)
            .map(Self::Did)
            .ok_or(WireError::Malformed("a reply to a sweep"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const LINE: &str =
        "removed=1 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0 zfs removed=2";

    #[test]
    fn a_sweep_is_one_word_and_anything_else_is_a_run_or_nothing() {
        assert_eq!(CycleAsk::Sweep.encode(), "sweep\n");
        assert_eq!(CycleAsk::decode("sweep"), Ok(CycleAsk::Sweep));
        let run = CycleRequest::decode("cycle vg=vg0 lv=data").unwrap();
        assert_eq!(
            CycleAsk::Run(run.clone()).encode(),
            "cycle vg=vg0 lv=data\n"
        );
        assert_eq!(
            CycleAsk::decode("cycle vg=vg0 lv=data"),
            Ok(CycleAsk::Run(run))
        );
        for bad in ["", "sweep ", " sweep", "sweep x=1", "Sweep", "sweep\n"] {
            assert!(CycleAsk::decode(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn what_was_swept_decodes_to_what_was_encoded() {
        let did = Swept::Did(Counts::new(LINE).unwrap());
        assert_eq!(did.encode(), format!("SWEPT {LINE}\n"));
        assert_eq!(Swept::decode(&format!("SWEPT {LINE}")), Ok(did));
        assert_eq!(Swept::Failed.encode(), "ERR failed\n");
        assert_eq!(Swept::decode("ERR failed"), Ok(Swept::Failed));
    }

    #[test]
    fn counts_are_words_numbers_and_equals_and_fit_in_a_line() {
        assert_eq!(Counts::new(LINE).unwrap().as_str(), LINE);
        for bad in [
            "",
            " removed=1",
            "removed=1 ",
            "removed=1  kept=0",
            "Removed=1",
            "removed=1\nkept=0",
            "name=/dev/vg0",
            "removed=1;kept=0",
            "volume=vg0-data",
        ] {
            assert_eq!(Counts::new(bad), None, "{bad:?}");
        }
        let most = "a".repeat(MAX_LINE - DONE.len());
        assert!(Counts::new(&most).is_some());
        assert_eq!(Counts::new(&format!("{most}a")), None);
    }

    #[test]
    fn a_reply_that_is_not_one_of_the_two_is_not_a_reply() {
        for bad in [
            "",
            "SWEPT",
            "SWEPT ",
            "SWEPT  removed=1",
            "swept removed=1",
            "OK removed=1",
            "ERR busy",
            "SWEPT removed=1 /etc/passwd",
        ] {
            assert!(Swept::decode(bad).is_err(), "{bad:?}");
        }
    }
}
