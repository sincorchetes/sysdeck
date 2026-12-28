//! The rules of a grant: the lines of tmpfiles that the package ships, and only the shapes it
//! uses. `z PATH MODE USER GROUP -` changes what is there, `f` makes a file and `d` a folder. A line
//! of any other shape is a fault, with its number: the file is root's, and it is still read as if
//! it were not.

use std::fmt;

/// A file of rules is short.
pub const MOST_BYTES: usize = 16 * 1024;
pub const MOST_RULES: usize = 64;
const MOST_LINE: usize = 512;
/// Where a grant may reach: the configuration of the system and selinuxfs, nothing else.
const PLACES: [&str; 2] = ["/etc/", "/sys/fs/selinux/"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `z`: the owner, the group and the mode of what is there.
    Adjust,
    /// `f`: a file, made if it is not there.
    File,
    /// `d`: a folder, made if it is not there.
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub kind: Kind,
    /// Absolute. Its last part may start with one `*` (`*.repo`, `*`), in a `z` rule only.
    pub path: String,
    pub mode: u32,
    /// `None` is `-`: left as it is.
    pub user: Option<String>,
    pub group: Option<String>,
}

impl Rule {
    /// The group that is given the path, if the rule gives it to one that is not root's.
    pub fn grantee(&self) -> Option<&str> {
        self.group.as_deref().filter(|group| *group != "root")
    }

    /// The folder and the end of the names of a rule with a `*`.
    pub fn pattern(&self) -> Option<(&str, &str)> {
        let (folder, last) = self.path.rsplit_once('/')?;
        Some((folder, last.strip_prefix('*')?))
    }
}

/// Why a file of rules is not one, with the number of the line where it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    TooLong,
    TooMany,
    Shape(usize),
    Kind(usize),
    Path(usize),
    Mode(usize),
    Name(usize),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "it is longer than a file of rules"),
            Self::TooMany => write!(f, "it has more rules than a grant"),
            Self::Shape(line) => write!(f, "line {line} is not `KIND PATH MODE USER GROUP -`"),
            Self::Kind(line) => write!(f, "line {line} is not a z, f or d rule"),
            Self::Path(line) => write!(f, "line {line} has a path that a grant may not have"),
            Self::Mode(line) => write!(f, "line {line} has a mode that a grant may not have"),
            Self::Name(line) => write!(f, "line {line} has a user or a group that is not a name"),
        }
    }
}

pub fn parse(text: &str) -> Result<Vec<Rule>, Fault> {
    if text.len() > MOST_BYTES {
        return Err(Fault::TooLong);
    }
    let mut rules = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let number = index.saturating_add(1);
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if rules.len() == MOST_RULES {
            return Err(Fault::TooMany);
        }
        rules.push(rule(line, number)?);
    }
    Ok(rules)
}

fn rule(line: &str, number: usize) -> Result<Rule, Fault> {
    if line.len() > MOST_LINE {
        return Err(Fault::Shape(number));
    }
    let fields: Vec<&str> = line.split_ascii_whitespace().collect();
    let [kind, path, mode, user, group, "-"] = fields.as_slice() else {
        return Err(Fault::Shape(number));
    };
    let kind = match *kind {
        "z" => Kind::Adjust,
        "f" => Kind::File,
        "d" => Kind::Folder,
        _ => return Err(Fault::Kind(number)),
    };
    if !is_path(path, kind) {
        return Err(Fault::Path(number));
    }
    Ok(Rule {
        kind,
        path: (*path).to_owned(),
        mode: mode_of(mode).ok_or(Fault::Mode(number))?,
        user: name(user).ok_or(Fault::Name(number))?,
        group: name(group).ok_or(Fault::Name(number))?,
    })
}

/// Absolute, under one of the places, plain parts, and at most one `*` that starts the last part
/// of a `z` rule.
fn is_path(path: &str, kind: Kind) -> bool {
    let inside = PLACES.iter().any(|place| path.starts_with(place));
    let mut parts: Vec<&str> = path.split('/').skip(1).collect();
    let Some(last) = parts.pop() else {
        return false;
    };
    let plain = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    let last_is_fine = match last.strip_prefix('*') {
        Some(end) => kind == Kind::Adjust && (end.is_empty() || plain(end)),
        None => plain(last),
    };
    inside && parts.iter().all(|part| plain(part)) && last_is_fine
}

/// Four octal digits, with no set-user or set-group bit and no right to write for everyone.
fn mode_of(text: &str) -> Option<u32> {
    if text.len() != 4 || !text.bytes().all(|b| (b'0'..=b'7').contains(&b)) {
        return None;
    }
    let mode = u32::from_str_radix(text, 8).ok()?;
    (mode & 0o6002 == 0).then_some(mode)
}

/// `-`, or the name of a user or a group as sysusers makes them.
fn name(text: &str) -> Option<Option<String>> {
    if text == "-" {
        return Some(None);
    }
    let fine = text.len() <= 32
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    fine.then(|| Some(text.to_owned()))
}

#[cfg(test)]
mod tests;
