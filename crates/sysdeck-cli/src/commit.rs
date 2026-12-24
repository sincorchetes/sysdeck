//! What is kept of a revision before it is shown. The build script of this crate includes this file
//! too, so what it checks is what the tests try.

/// The most characters kept of a name of a revision that is not a plain hash (`1a2b3c4-dirty`).
const LONGEST: usize = 24;
/// A hash is cut to this many digits, the length `git rev-parse --short=8` gives.
const SHORT: usize = 8;

/// The revision to show, or `None` when `raw` is empty or holds anything but letters, digits and
/// `-`: a revision comes from the environment of the build, so it is not trusted to be printable.
pub fn clean(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let plain = !raw.is_empty() && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !plain {
        return None;
    }
    let hash = raw.chars().all(|c| c.is_ascii_hexdigit());
    let kept = if hash { SHORT } else { LONGEST };
    Some(raw.chars().take(kept).collect())
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn a_full_hash_is_cut_to_eight_digits() {
        let full = "1e8ebfa825c63cda61dd2436e6c04b330b438dee";
        assert_eq!(clean(full), Some("1e8ebfa8".to_owned()));
    }

    #[test]
    fn a_short_hash_stays_as_it_is() {
        assert_eq!(clean("1e8ebfa"), Some("1e8ebfa".to_owned()));
        assert_eq!(clean("1e8ebfa8"), Some("1e8ebfa8".to_owned()));
    }

    #[test]
    fn a_name_that_is_not_a_hash_is_kept_up_to_a_bound() {
        assert_eq!(clean("1e8ebfa-dirty"), Some("1e8ebfa-dirty".to_owned()));
        let long = "x".repeat(100);
        assert_eq!(clean(&long).map(|c| c.len()), Some(24));
    }

    #[test]
    fn the_spaces_around_it_are_dropped() {
        assert_eq!(clean(" 1e8ebfa8\n"), Some("1e8ebfa8".to_owned()));
    }

    #[test]
    fn nothing_that_could_be_printed_as_a_command_is_kept() {
        for raw in ["", "  ", "a b", "a\u{1b}[31m", "a;b", "é", "a/b"] {
            assert_eq!(clean(raw), None, "{raw:?}");
        }
    }
}
