//! The names ZFS is given: pools, datasets, snapshots and the devices of a pool. Each is
//! checked by what it may hold, never by what ZFS would accept.

/// Longest name of anything, and of a path.
pub const MAX_NAME: usize = 200;

/// Where nothing is ever mounted by us, nor under. The text is only the first check: the path is
/// walked on the disk too before it is set (`mountpoint.rs`), since a link would lead elsewhere.
const KEPT: [&str; 20] = [
    "/", "/boot", "/nix", "/usr", "/var", "/etc", "/proc", "/sys", "/dev", "/run", "/bin", "/sbin",
    "/lib", "/root", "/lib64", "/lib32", "/libx32", "/efi", "/opt", "/tmp",
];

/// Words ZFS reads as something else in the line of a new pool.
const RESERVED: [&str; 7] = [
    "mirror", "raidz", "spare", "log", "cache", "draid", "special",
];

fn is_part(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '-'))
}

/// A pool: starts with a letter, is not a word of the command line and is not `c0`, `c1`...
pub fn is_pool(name: &str) -> bool {
    let mut chars = name.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let digit_after_c =
        name.starts_with('c') && name[1..].starts_with(|c: char| c.is_ascii_digit());
    first
        && name.len() <= MAX_NAME
        && is_part(name)
        && !digit_after_c
        && !RESERVED.iter().any(|word| name.starts_with(word))
}

/// A dataset: a pool and then names between `/`.
pub fn is_dataset(name: &str) -> bool {
    let mut parts = name.split('/');
    name.len() <= MAX_NAME
        && parts.next().is_some_and(is_pool)
        && parts.all(|part| is_part(part) && !part.starts_with('-'))
}

/// A dataset inside a pool, not the pool's own.
pub fn is_child_dataset(name: &str) -> bool {
    is_dataset(name) && name.contains('/')
}

/// What is after the `@` of a snapshot.
pub fn is_label(label: &str) -> bool {
    label.len() <= MAX_NAME && is_part(label) && !label.starts_with('-')
}

/// `dataset@label`.
pub fn is_snapshot(name: &str) -> bool {
    name.split_once('@')
        .is_some_and(|(dataset, label)| is_dataset(dataset) && is_label(label))
}

/// The guid of a pool or a dataset: a number.
pub fn is_guid(text: &str) -> bool {
    (1..=20).contains(&text.len()) && text.chars().all(|c| c.is_ascii_digit())
}

/// A device for a pool: a path under `/dev`, with no `..` in it.
pub fn is_device(path: &str) -> bool {
    path.strip_prefix("/dev/").is_some_and(|rest| {
        path.len() <= MAX_NAME
            && rest
                .split('/')
                .all(|part| is_part(part) && !part.starts_with('-'))
    })
}

/// A mountpoint: a word ZFS knows or a path that is not one the system stands on.
pub fn is_mountpoint(text: &str) -> bool {
    if matches!(text, "none" | "legacy") {
        return true;
    }
    let clean = text.len() <= MAX_NAME
        && text.starts_with('/')
        && text[1..]
            .split('/')
            .all(|part| is_part(part) && part.chars().all(|c| c != ':'));
    clean && !KEPT.iter().any(|kept| under(text, kept))
}

/// Whether `path` is `place` or inside it; `/` holds only itself so that `/srv` is allowed.
fn under(path: &str, place: &str) -> bool {
    path == place
        || (place != "/"
            && path
                .strip_prefix(place)
                .is_some_and(|rest| rest.starts_with('/')))
}

#[cfg(test)]
mod tests;
