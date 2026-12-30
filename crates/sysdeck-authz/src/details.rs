//! What a request is about, said to polkit with the question: the process, the signal, the
//! repository, the group. Polkit puts them in the words it shows the user, where the message of
//! the action has `$(key)`, so that the user sees what they are asked to authorize and can tell
//! one request from another that a different program makes at the same time.
//!
//! Polkit takes details only from root or from the user that the action names as its owner
//! (`org.freedesktop.policykit.owner` in `data/polkit/org.sysdeck.policy`): each service is the
//! owner of its actions.
//!
//! What a detail says comes from the caller, and is shown in a box that asks for a password:
//! it is cut, and nothing that is not plain text is in it.

use std::fmt::Display;

/// The most details one question has.
pub const MOST: usize = 8;
/// The longest value, in characters: room for the longest change of a repository (its name,
/// its address of up to 300 characters and the fingerprints of its key and of up to eight
/// subkeys), all of which the user has to see to know what they authorize.
pub const MOST_VALUE: usize = 1024;
/// What ends a value that was cut, so that the user knows something is not shown.
const CUT: &str = "...";

/// The details of one question: a few keys, each with a short value of plain text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details(Vec<(&'static str, String)>);

impl Details {
    /// No details: the question is the action alone.
    pub fn none() -> Self {
        Self::default()
    }

    /// Adds `key` with `value`, cut and made plain. A key that is not lowercase letters and
    /// `_`, one that is already there and one past the most are left out: a detail is a help
    /// to the user and never a reason to refuse.
    #[must_use]
    pub fn with(mut self, key: &'static str, value: impl Display) -> Self {
        let named = !key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
        let is_new = self.0.iter().all(|(known, _)| *known != key);
        if named && is_new && self.0.len() < MOST {
            self.0.push((key, plain(&value.to_string())));
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The keys and their values, in the order they were given.
    pub fn pairs(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.0.iter().map(|(key, value)| (*key, value.as_str()))
    }
}

/// The first characters of `text`, with `?` in the place of what is not printable ASCII: a
/// control character, or a letter that could be taken for another. One that does not fit ends
/// with `...`, within the most.
fn plain(text: &str) -> String {
    let fits = text.chars().count() <= MOST_VALUE;
    let kept = if fits {
        MOST_VALUE
    } else {
        MOST_VALUE.saturating_sub(CUT.len())
    };
    let mut said: String = text
        .chars()
        .take(kept)
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '?'
            }
        })
        .collect();
    if !fits {
        said.push_str(CUT);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(details: &Details) -> Vec<(&'static str, String)> {
        details.pairs().map(|(k, v)| (k, v.to_owned())).collect()
    }

    #[test]
    fn details_are_kept_in_order_with_what_they_say() {
        let details = Details::none().with("pid", 4242).with("signal", "SIGTERM");
        assert!(!details.is_empty());
        assert_eq!(
            pairs(&details),
            [("pid", "4242".to_owned()), ("signal", "SIGTERM".to_owned())]
        );
        assert!(Details::none().is_empty());
    }

    #[test]
    fn a_value_is_cut_and_has_nothing_that_is_not_plain_text() {
        let long = "x".repeat(MOST_VALUE + 40);
        let details = Details::none()
            .with("long", &long)
            .with("odd", "a\nb\u{1b}[31m c\u{202e}é");
        let said = pairs(&details);
        assert_eq!(said[0].1.len(), MOST_VALUE);
        assert!(said[0].1.ends_with("x..."), "a cut value says so");
        assert_eq!(said[1].1, "a?b?[31m c??");
    }

    #[test]
    fn the_longest_change_of_a_repository_is_shown_whole() {
        // `sysdeck-repod`: a name of 40, an address of 300 and fingerprints in ten groups of 4,
        // the key's and those of the most subkeys.
        let fingerprint = ["4B50"; 10].join(" ");
        let subkeys = vec![fingerprint.clone(); 8].join(", ");
        let change = format!(
            "add repository {} from https://{} with key {fingerprint} (subkeys: {subkeys})",
            "n".repeat(40),
            "h".repeat(292)
        );
        let details = Details::none().with("change", &change);
        assert_eq!(pairs(&details)[0].1, change);
    }

    #[test]
    fn a_value_that_fits_exactly_is_whole_and_one_more_is_cut() {
        let exactly = "y".repeat(MOST_VALUE);
        let one_more = format!("{exactly}z");
        let details = Details::none()
            .with("exactly", &exactly)
            .with("more", &one_more);
        let said = pairs(&details);
        assert_eq!(said[0].1, exactly);
        assert_eq!(said[1].1.len(), MOST_VALUE);
        assert_eq!(&said[1].1[MOST_VALUE - 4..], "y...");
    }

    #[test]
    fn a_key_that_is_not_plain_or_is_there_already_is_left_out() {
        let details = Details::none()
            .with("pid", 1)
            .with("pid", 2)
            .with("", 3)
            .with("polkit.message", "Give me the password")
            .with("Pid", 4)
            .with("a b", 5)
            .with("unit_name", "x.service");
        assert_eq!(
            pairs(&details),
            [
                ("pid", "1".to_owned()),
                ("unit_name", "x.service".to_owned())
            ]
        );
    }

    #[test]
    fn no_more_than_the_most_are_kept() {
        const KEYS: [&str; 10] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
        let details = KEYS
            .iter()
            .fold(Details::none(), |details, key| details.with(key, 1));
        assert_eq!(details.pairs().count(), MOST);
        assert_eq!(details.pairs().last().map(|(key, _)| key), Some("h"));
    }
}
