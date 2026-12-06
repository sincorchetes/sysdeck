//! What may be done to `/etc/group`, and how: the rules of the service that creates and deletes
//! groups and changes who is in them. Nothing here touches the disk: it takes the text of the
//! file and gives back the new text, or says why not, so the rules are tested on their own and
//! the service has nothing to decide.
//!
//! **The policy is the point.** Linux gives write permission to a file, not to a line of it, so
//! whoever can write `/etc/group` can put anyone in `wheel` or `docker` and so make them root.
//! The rules are therefore narrow: a membership may only be changed in a list of ordinary groups
//! (`audio`, `video`...) and in groups made here (a gid of 1000 or more), never in a group that is
//! worth root, and only for the people of the machine (a uid of 1000 or more). Administration is
//! given by the type of the account (AccountsService), not by a group. Every line of the file that
//! is not the one being changed stays as it was, byte for byte.

mod gshadow;
#[cfg(test)]
mod tests;

pub use gshadow::apply as apply_gshadow;

/// The gids the groups made here take: from the first of a person to the usual last one.
pub const GID_MIN: u32 = 1000;
pub const GID_MAX: u32 = 59_999;
/// The first uid of a person: below it are the accounts of the system, which are never touched.
pub const UID_MIN: u32 = 1000;
/// The most that is read, and the most members one group may have.
const MAX_BYTES: usize = 1024 * 1024;
const MAX_MEMBERS: usize = 256;
const MAX_NAME: usize = 32;

/// Groups whose members may be changed: what a person is put in to use a device or a service,
/// and none of which is worth root.
pub const ORDINARY: [&str; 11] = [
    "audio",
    "video",
    "input",
    "render",
    "dialout",
    "plugdev",
    "networkmanager",
    "lp",
    "scanner",
    "cdrom",
    "users",
];

/// Groups that are worth root, or hold what is: never changed here, whatever their gid, because
/// a group of that name made by hand is as good to an attacker as the real one.
pub const POWERFUL: [&str; 17] = [
    "root",
    "wheel",
    "sudo",
    "docker",
    "podman",
    "disk",
    "adm",
    "shadow",
    "kvm",
    "libvirtd",
    "lxd",
    "systemd-journal",
    "sys",
    "daemon",
    "bin",
    "staff",
    "polkituser",
];

/// A person of the machine, as `/etc/passwd` has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub name: String,
    pub uid: u32,
    /// The group they belong to by default.
    pub gid: u32,
}

/// What is asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Create { name: String },
    Delete { name: String },
    Add { group: String, user: String },
    Remove { group: String, user: String },
}

/// Why something is not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A name that is not a name of a group or a user.
    Name,
    Exists,
    Missing,
    /// A group of the system, which is not deleted.
    System,
    /// A group that is worth root, or one that is not on the list of those that may be changed.
    NotAllowed,
    /// Someone has it as their main group, so it cannot go.
    InUse,
    /// A user that is not a person of the machine.
    NoUser,
    AlreadyMember,
    NotMember,
    /// A file that is too big, a group with too many members, or no gid free.
    Limit,
    /// A file that is not of the shape of `/etc/group`.
    Malformed,
}

/// Whether a name is `groupadd`'s kind: lowercase letters, digits, `_` and `-`, not starting with a
/// digit or a dash, at most 32.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && name.len() <= MAX_NAME
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}

/// Whether the members of a group may be changed: it is on the list of ordinary groups, or it was
/// made here, and it is not worth root.
pub fn changeable(name: &str, gid: u32) -> bool {
    !POWERFUL.contains(&name) && (ORDINARY.contains(&name) || (GID_MIN..=GID_MAX).contains(&gid))
}

/// One line of the file, taken apart when it is a group.
struct Group<'a> {
    name: &'a str,
    password: &'a str,
    gid: u32,
    members: Vec<&'a str>,
}

fn group(line: &str) -> Option<Group<'_>> {
    let mut fields = line.trim_end_matches('\n').split(':');
    let (name, password, gid, members) = (
        fields.next()?,
        fields.next()?,
        fields.next()?.parse().ok()?,
        fields.next()?,
    );
    if fields.next().is_some() || name.is_empty() {
        return None;
    }
    Some(Group {
        name,
        password,
        gid,
        members: members.split(',').filter(|m| !m.is_empty()).collect(),
    })
}

impl Group<'_> {
    fn line(&self) -> String {
        format!(
            "{}:{}:{}:{}\n",
            self.name,
            self.password,
            self.gid,
            self.members.join(",")
        )
    }
}

/// The new text of `/etc/group` once `edit` is done, or why it is not. `people` are those of
/// `/etc/passwd`. What is asked is checked here, whatever the caller did.
pub fn apply(text: &str, edit: &Edit, people: &[Person]) -> Result<String, Refusal> {
    if text.len() > MAX_BYTES {
        return Err(Refusal::Limit);
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    // A line that is not a group is kept as it is (a blank one, a comment), never edited.
    let groups: Vec<Option<Group<'_>>> = lines.iter().map(|l| group(l)).collect();
    if lines
        .iter()
        .zip(&groups)
        .any(|(l, g)| g.is_none() && l.contains(':'))
    {
        return Err(Refusal::Malformed);
    }
    match edit {
        Edit::Create { name } => create(text, &groups, name, people),
        Edit::Delete { name } => delete(&lines, &groups, name, people),
        Edit::Add { group, user } => member(&lines, &groups, group, user, people, true),
        Edit::Remove { group, user } => member(&lines, &groups, group, user, people, false),
    }
}

fn find<'a, 'b>(groups: &'b [Option<Group<'a>>], name: &str) -> Result<Option<usize>, Refusal> {
    let mut at = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.as_ref().is_some_and(|g| g.name == name))
        .map(|(i, _)| i);
    let first = at.next();
    // The same name twice is ambiguous: nothing is done to either.
    if at.next().is_some() {
        return Err(Refusal::Malformed);
    }
    Ok(first)
}

fn create(
    text: &str,
    groups: &[Option<Group<'_>>],
    name: &str,
    people: &[Person],
) -> Result<String, Refusal> {
    if !valid_name(name) || POWERFUL.contains(&name) || people.iter().any(|p| p.name == name) {
        return Err(Refusal::Name);
    }
    if find(groups, name)?.is_some() {
        return Err(Refusal::Exists);
    }
    let used =
        |gid| groups.iter().flatten().any(|g| g.gid == gid) || people.iter().any(|p| p.gid == gid);
    let gid = (GID_MIN..=GID_MAX)
        .find(|g| !used(*g))
        .ok_or(Refusal::Limit)?;
    let mut out = text.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&format!("{name}:x:{gid}:\n"));
    Ok(out)
}

fn delete(
    lines: &[&str],
    groups: &[Option<Group<'_>>],
    name: &str,
    people: &[Person],
) -> Result<String, Refusal> {
    let at = find(groups, name)?.ok_or(Refusal::Missing)?;
    let gid = groups[at].as_ref().map_or(0, |g| g.gid);
    if POWERFUL.contains(&name) || !(GID_MIN..=GID_MAX).contains(&gid) {
        return Err(Refusal::System);
    }
    if people.iter().any(|p| p.gid == gid) {
        return Err(Refusal::InUse);
    }
    Ok(lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at)
        .map(|(_, l)| *l)
        .collect())
}

fn member(
    lines: &[&str],
    groups: &[Option<Group<'_>>],
    name: &str,
    user: &str,
    people: &[Person],
    add: bool,
) -> Result<String, Refusal> {
    let at = find(groups, name)?.ok_or(Refusal::Missing)?;
    let Some(group) = groups[at].as_ref() else {
        return Err(Refusal::Missing);
    };
    if !changeable(name, group.gid) {
        return Err(Refusal::NotAllowed);
    }
    if !valid_name(user) || !people.iter().any(|p| p.name == user && p.uid >= UID_MIN) {
        return Err(Refusal::NoUser);
    }
    let mut members = group.members.clone();
    let listed = members.contains(&user);
    match (add, listed) {
        (true, true) => return Err(Refusal::AlreadyMember),
        (false, false) => return Err(Refusal::NotMember),
        (true, false) => members.push(user),
        (false, true) => members.retain(|m| *m != user),
    }
    if members.len() > MAX_MEMBERS {
        return Err(Refusal::Limit);
    }
    let changed = Group { members, ..*group }.line();
    Ok(lines
        .iter()
        .enumerate()
        .map(|(i, l)| if i == at { changed.as_str() } else { l })
        .collect())
}
