//! What the fake keeps: the rule of `KeepPolicy` over times, and the glob of the excludes.
//! Calendar periods are fixed lengths (day, 7 days, 30 days, 365 days): a stand-in for the
//! real calendar, enough for the callers' tests.

use crate::{id::NodeId, retention::KeepPolicy, spec::BackupSpec};

const DAY: i64 = 86_400;

/// Indexes (into `times`) to keep. `times` is any order; ties keep the later index.
pub(super) fn kept(times: &[i64], policy: &KeepPolicy) -> Vec<usize> {
    let mut newest_first: Vec<usize> = (0..times.len()).collect();
    newest_first.sort_by_key(|&i| std::cmp::Reverse((times[i], i)));
    let mut keep = Vec::new();
    keep.extend(newest_first.iter().take(policy.last() as usize));
    for (count, period) in [
        (policy.daily(), DAY),
        (policy.weekly(), 7 * DAY),
        (policy.monthly(), 30 * DAY),
        (policy.yearly(), 365 * DAY),
    ] {
        let mut seen = Vec::new();
        for &i in &newest_first {
            let bucket = times[i].div_euclid(period);
            if seen.len() < count as usize && !seen.contains(&bucket) {
                seen.push(bucket);
                keep.push(i);
            }
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// Whether the path matches a pattern of the backup. A pattern that starts with `/` is anchored at
/// the root of the source (`/tmp` is the `tmp` of the root and not every `tmp` below it); any other
/// is matched against each name of the path.
pub(super) fn excluded(spec: &BackupSpec, relative: &str) -> bool {
    let names: Vec<&str> = relative.split('/').collect();
    spec.excludes()
        .iter()
        .any(|pattern| match pattern.as_str().strip_prefix('/') {
            Some(anchored) => {
                let parts: Vec<&str> = anchored.split('/').collect();
                names.len() >= parts.len()
                    && parts.iter().zip(&names).all(|(p, name)| glob(p, name))
            }
            None => names.iter().any(|name| glob(pattern.as_str(), name)),
        })
}

/// A 64-digit hex id made of a number, for the ids of the fake.
pub(super) fn hex64(n: u64) -> String {
    format!("{n:016x}").repeat(4)
}

/// What stands for the content id of a file (FNV-1a of its bytes, not a cryptographic hash).
pub(super) fn fingerprint(data: &[u8]) -> NodeId {
    let sum = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    });
    NodeId::new(&hex64(sum)).unwrap_or_else(|_| unreachable!())
}

/// `*` matches any run of characters inside one name, `?` one character; the rest is literal.
pub(super) fn glob(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|skip| go(rest, &n[skip..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => n.first() == Some(c) && go(rest, &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(last: u32, daily: u32, weekly: u32, monthly: u32, yearly: u32) -> KeepPolicy {
        KeepPolicy::new(last, daily, weekly, monthly, yearly).unwrap()
    }

    #[test]
    fn last_keeps_the_newest() {
        assert_eq!(kept(&[10, 30, 20, 40], &policy(2, 0, 0, 0, 0)), [1, 3]);
    }

    #[test]
    fn daily_keeps_one_per_day_for_n_days() {
        let times = [0, 100, DAY, DAY + 5, 2 * DAY];
        assert_eq!(kept(&times, &policy(0, 2, 0, 0, 0)), [3, 4]);
        assert_eq!(kept(&times, &policy(0, 3, 0, 0, 0)), [1, 3, 4]);
    }

    #[test]
    fn weekly_monthly_and_yearly_use_longer_periods() {
        let times = [0, 8 * DAY, 40 * DAY, 400 * DAY];
        assert_eq!(kept(&times, &policy(0, 0, 2, 0, 0)), [2, 3]);
        assert_eq!(kept(&times, &policy(0, 0, 0, 2, 0)), [2, 3]);
        assert_eq!(kept(&times, &policy(0, 0, 0, 0, 2)), [2, 3]);
    }

    #[test]
    fn the_fingerprint_is_fnv_1a_of_the_bytes() {
        assert_eq!(fingerprint(b"").as_str(), hex64(0xcbf2_9ce4_8422_2325));
        assert_eq!(fingerprint(b"a").as_str(), hex64(0xaf63_dc4c_8601_ec8c));
    }

    #[test]
    fn a_period_keeps_one_however_many_fall_in_it() {
        let in_a_week = [0, 2 * DAY, 3 * DAY];
        assert_eq!(kept(&in_a_week, &policy(0, 0, 2, 0, 0)), [2]);
        let in_a_month = [0, 10 * DAY, 20 * DAY];
        assert_eq!(kept(&in_a_month, &policy(0, 0, 0, 2, 0)), [2]);
        let in_a_year = [0, 100 * DAY, 200 * DAY];
        assert_eq!(kept(&in_a_year, &policy(0, 0, 0, 0, 2)), [2]);
    }

    #[test]
    fn rules_add_up_without_repeats() {
        let times = [0, DAY, 2 * DAY];
        assert_eq!(kept(&times, &policy(1, 3, 0, 0, 0)), [0, 1, 2]);
        assert_eq!(kept(&[], &policy(1, 0, 0, 0, 0)), Vec::<usize>::new());
    }

    #[test]
    fn globs_match_inside_one_name() {
        assert!(glob("*.tmp", "a.tmp"));
        assert!(glob("*.tmp", ".tmp"));
        assert!(!glob("*.tmp", "a.tmp2"));
        assert!(glob("a?c", "abc"));
        assert!(!glob("a?c", "ac"));
        assert!(glob("node_modules", "node_modules"));
        assert!(!glob("node_modules", "node_module"));
        assert!(glob("*", ""));
    }
}
