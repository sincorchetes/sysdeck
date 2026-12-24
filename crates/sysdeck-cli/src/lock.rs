//! The commit of a dependency taken from git, read from the `Cargo.lock` that pins it: so a program
//! can say which compositor it was built with, in or out of a checkout.

use crate::commit;

/// The revision of the package `package` that comes from git: what follows the `#` of its
/// `source`, cut as `commit::clean` does. `None` if the package is not there, or not from git.
pub fn git_revision(lock: &str, package: &str) -> Option<String> {
    let wanted = format!("name = \"{package}\"");
    let mut inside = false;
    for line in lock.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            inside = false;
        } else if line == wanted {
            inside = true;
        } else if inside && let Some(source) = line.strip_prefix("source = \"git+") {
            let (_, revision) = source.split_once('#')?;
            return commit::clean(revision.trim_end_matches('"'));
        }
    }
    None
}

#[cfg(test)]
mod tests;
