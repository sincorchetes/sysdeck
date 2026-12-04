//! What PackageKit cannot install with pacman and the user can: builds optimized for a level of
//! the processor (`x86_64_v3`, `x86_64_v4`), which PackageKit refuses because it only knows the
//! architecture of the machine. sysdeck never runs the command: it is written in the terminal for
//! the user to read and run, so only plain names ever reach it.

use crate::model::PackageId;

/// What updates the whole system.
pub const UPGRADE_COMMAND: &str = "sudo pacman -Syu";
/// What opens the repositories of pacman, which are in a file that can also run commands as
/// root, so no service of ours writes it.
pub const EDIT_REPOS_COMMAND: &str = "sudoedit /etc/pacman.conf";
/// Longest name of a package or repository written in a command.
const MAX_WORD: usize = 100;

pub fn is_optimized(id: &PackageId) -> bool {
    id.arch().starts_with("x86_64_v")
}

/// The characters pacman allows in a name, none of which means anything to a shell.
fn plain(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= MAX_WORD
        && !word.starts_with(['-', '.'])
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._+-".contains(c))
}

/// The command that installs these, each from its repository. `None` if any name is not one
/// that can safely be written.
pub fn install_command(ids: &[PackageId]) -> Option<String> {
    let named: Option<Vec<String>> = ids
        .iter()
        .map(|id| {
            let (name, repo) = (id.name(), id.source());
            // What is installed says so instead of naming a repository.
            let listed = !repo.is_empty() && !repo.starts_with("installed");
            (plain(name) && (!listed || plain(repo))).then(|| {
                if listed {
                    format!("{repo}/{name}")
                } else {
                    name.to_owned()
                }
            })
        })
        .collect();
    named
        .filter(|n| !n.is_empty())
        .map(|n| format!("sudo pacman -S {}", n.join(" ")))
}

/// The command that installs a package file. `None` if its path has anything a shell would read.
pub fn file_command(path: &str) -> Option<String> {
    let plain = path.starts_with('/')
        && path
            .chars()
            // pacman names a file with its epoch, which has a colon.
            .all(|c| c.is_ascii_alphanumeric() || "/@._+-:".contains(c));
    plain.then(|| format!("sudo pacman -U {path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> PackageId {
        PackageId::parse(text).unwrap()
    }

    #[test]
    fn only_a_level_of_the_processor_is_optimized() {
        assert!(is_optimized(&id("gimp;3;x86_64_v4;cachyos-extra-znver4")));
        assert!(!is_optimized(&id("gimp;3;x86_64;extra")));
        assert!(!is_optimized(&id("gimp;3;any;extra")));
    }

    #[test]
    fn the_command_names_each_with_its_repository() {
        let ids = [id("gimp;3;x86_64_v4;extra-v4"), id("gtk+;1;any;")];
        assert_eq!(
            install_command(&ids).as_deref(),
            Some("sudo pacman -S extra-v4/gimp gtk+")
        );
    }

    #[test]
    fn nothing_that_a_shell_would_read_is_written() {
        for bad in [
            "a;1;any;x$(id)",
            "a b;1;any;extra",
            "-Rns;1;any;extra",
            "a|b;1;any;extra",
        ] {
            // Some are not even ids.
            let written = PackageId::parse(bad).and_then(|id| install_command(&[id]));
            assert_eq!(written, None, "{bad}");
        }
        assert_eq!(install_command(&[]), None);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn a_file_of_the_cache_is_written_and_nothing_a_shell_would_read() {
        let cached = "/var/cache/pacman/pkg/a-1:2.0-1-any.pkg.tar.zst";
        assert_eq!(
            file_command(cached),
            Some(format!("sudo pacman -U {cached}"))
        );
        for bad in [
            "a.pkg.tar.zst",
            "/tmp/a b",
            "/tmp/$(id)",
            "/tmp/a;b",
            "/tmp/a\n",
        ] {
            assert_eq!(file_command(bad), None, "{bad:?}");
        }
    }
}
