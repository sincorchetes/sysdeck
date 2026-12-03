//! What kernel.org says about the releases of Linux, and what that means for the kernel that runs.
//!
//! The answer is untrusted: it is parsed strictly (a version, a date and a moniker must have the
//! shape they have on kernel.org), at most [`MAX_RELEASES`] are kept, and what does not fit is
//! left out. Nothing here touches the network (see `fetch`): it only reads text.

use serde_json::Value;

/// Most releases kept: kernel.org lists about ten.
pub const MAX_RELEASES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moniker {
    /// The tree of Linus Torvalds: the release candidate of the next version.
    Mainline,
    Stable,
    /// A series that is kept for years.
    Longterm,
}

impl Moniker {
    fn of(word: &str) -> Option<Self> {
        match word {
            "mainline" => Some(Self::Mainline),
            "stable" => Some(Self::Stable),
            "longterm" => Some(Self::Longterm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub moniker: Moniker,
    pub version: String,
    /// kernel.org says this series is at the end of its life.
    pub eol: bool,
    /// `2026-11-30`, or empty when kernel.org gave none.
    pub date: String,
}

/// The numbers at the start of a version: `6.18.63-xanmod1` is 6, 18 and 63.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: String = text
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let parts: Vec<&str> = numbers.split('.').collect();
        let major = parts.first()?.parse().ok()?;
        let minor = parts.get(1)?.parse().ok()?;
        let patch = parts
            .get(2)
            .filter(|p| !p.is_empty())
            .map_or(Some(0), |p| p.parse().ok())?;
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    fn series(self) -> (u32, u32) {
        (self.major, self.minor)
    }
}

/// How the running kernel compares with what kernel.org lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The newest of its series.
    Latest(Moniker),
    /// Its series has a newer release.
    Behind { moniker: Moniker, latest: String },
    /// Newer than any release listed (a release candidate, or one's own build).
    Ahead,
    /// Its series is no longer maintained.
    EndOfLife,
    /// The version of the running kernel could not be understood.
    Unknown,
}

fn is_version(text: &str) -> bool {
    let (numbers, rc) = text
        .split_once("-rc")
        .map_or((text, None), |(n, r)| (n, Some(r)));
    let parts: Vec<&str> = numbers.split('.').collect();
    (2..=3).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()))
        && rc.is_none_or(|r| !r.is_empty() && r.len() <= 3 && r.chars().all(|c| c.is_ascii_digit()))
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

fn release(entry: &Value) -> Option<Release> {
    let moniker = Moniker::of(entry.get("moniker")?.as_str()?)?;
    let version = entry.get("version")?.as_str()?;
    if !is_version(version) {
        return None;
    }
    let date = entry
        .pointer("/released/isodate")
        .and_then(Value::as_str)
        .filter(|d| is_date(d))
        .unwrap_or_default();
    Some(Release {
        moniker,
        version: version.to_owned(),
        eol: entry.get("iseol").and_then(Value::as_bool).unwrap_or(false),
        date: date.to_owned(),
    })
}

/// The releases in the answer of kernel.org, or why it is not one.
pub fn parse(body: &str) -> Result<Vec<Release>, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|_| "kernel.org sent no JSON".to_owned())?;
    let entries = value
        .get("releases")
        .and_then(Value::as_array)
        .ok_or_else(|| "kernel.org sent no list of releases".to_owned())?;
    let releases: Vec<Release> = entries
        .iter()
        .take(MAX_RELEASES)
        .filter_map(release)
        .collect();
    if releases.is_empty() {
        return Err("kernel.org sent no release that could be read".to_owned());
    }
    Ok(releases)
}

/// Where the running kernel stands among `releases`.
pub fn compare(running: &str, releases: &[Release]) -> Verdict {
    let Some(mine) = Version::parse(running) else {
        return Verdict::Unknown;
    };
    let series_of = |r: &Release| Version::parse(&r.version).map(Version::series);
    let same = releases
        .iter()
        .find(|r| r.moniker != Moniker::Mainline && series_of(r) == Some(mine.series()));
    if let Some(found) = same {
        let latest = Version::parse(&found.version).unwrap_or(mine);
        return match (found.eol, mine.patch.cmp(&latest.patch)) {
            (true, _) => Verdict::EndOfLife,
            (false, std::cmp::Ordering::Equal) => Verdict::Latest(found.moniker),
            (false, std::cmp::Ordering::Less) => Verdict::Behind {
                moniker: found.moniker,
                latest: found.version.clone(),
            },
            (false, std::cmp::Ordering::Greater) => Verdict::Ahead,
        };
    }
    let newest = releases.iter().filter_map(series_of).max();
    match newest {
        Some(newest) if mine.series() >= newest => Verdict::Ahead,
        _ => Verdict::EndOfLife,
    }
}

#[cfg(test)]
mod tests;
