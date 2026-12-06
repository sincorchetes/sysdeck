//! What the panel shows, in its own terms. Everything that comes from the bus or from `/etc` is
//! untrusted: texts are cleaned and cut and the lists are bounded before they are kept.

/// Most of each thing kept.
pub const MAX_USERS: usize = 256;
pub const MAX_GROUPS: usize = 512;
pub const MAX_MEMBERS: usize = 256;
/// The longest text taken.
pub const MAX_TEXT: usize = 120;
/// The longest name of a user or a group (`useradd` takes 32).
pub const MAX_NAME: usize = 32;
/// The first uid of a person: below it are the accounts of the system, which are never touched.
pub const FIRST_PERSON: u32 = 1000;

/// A text from outside: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(MAX_TEXT)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Whether `name` can be the name of a new user: what `useradd` takes by default, lowercase
/// letters, digits, `_` and `-`, not starting with a digit or a dash, at most 32.
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && name.len() <= MAX_NAME
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
}

/// Whether `text` can be the full name of a new user: one line of printable text, cut short.
pub fn valid_full_name(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT && !text.chars().any(|c| c.is_control() || c == ':')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub uid: u32,
    pub name: String,
    pub full_name: String,
    pub admin: bool,
    pub locked: bool,
    pub home: String,
    pub shell: String,
    /// Seconds since the epoch of the last login, when the system knows.
    pub last_login: Option<i64>,
    /// The group the user belongs to by default, from `/etc/passwd`.
    pub gid: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub gid: u32,
    pub name: String,
    /// The users that `/etc/group` lists in it (not those that have it as their main group).
    pub members: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub users: Vec<User>,
    pub groups: Vec<Group>,
    /// The user running sysdeck, who is never deleted from here.
    pub me: u32,
}

impl Snapshot {
    /// The groups a user is in: the main one and those that list them.
    pub fn groups_of(&self, user: &User) -> Vec<&Group> {
        self.groups
            .iter()
            .filter(|g| Some(g.gid) == user.gid || g.members.contains(&user.name))
            .collect()
    }

    /// The users that have `group` as their main group.
    pub fn primary_of(&self, group: &Group) -> Vec<&User> {
        self.users
            .iter()
            .filter(|u| u.gid == Some(group.gid))
            .collect()
    }

    /// Whether a name is taken by a user or a group.
    pub fn name_taken(&self, name: &str) -> bool {
        name == "root"
            || self.users.iter().any(|u| u.name == name)
            || self.groups.iter().any(|g| g.name == name)
    }
}

#[cfg(test)]
mod tests;
