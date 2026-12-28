//! Why a grant was not given or taken away, said so that whoever reads it knows what to do.

use std::{fmt, io, path::PathBuf};

use crate::{files::is_link, rules::Fault};

#[derive(Debug)]
pub enum Error {
    /// The file of rules of the package is not one.
    Rules {
        file: PathBuf,
        fault: Fault,
    },
    /// A file that is believed is not its owner's alone.
    Untrusted(PathBuf),
    /// The group of the service is not in `/etc/group`.
    NoGroup(String),
    /// A symbolic link, or something that is neither a file nor a folder.
    Link(PathBuf),
    /// The record of how things were cannot be read.
    Record(PathBuf, &'static str),
    /// More paths than a grant has.
    TooMany(PathBuf),
    Io {
        path: PathBuf,
        error: io::Error,
    },
    /// `systemd-tmpfiles` did not apply the rules. `undone` says whether they were taken away.
    NotApplied {
        why: String,
        undone: bool,
    },
}

impl Error {
    /// The error of an operation on `path`: a link on the way is said as such.
    pub fn at(path: impl Into<PathBuf>) -> impl FnOnce(io::Error) -> Self {
        let path = path.into();
        move |error| {
            if is_link(&error) {
                Self::Link(path)
            } else {
                Self::Io { path, error }
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rules { file, fault } => write!(
                f,
                "{}: {fault}. The file comes with the package: install it again",
                file.display()
            ),
            Self::Untrusted(path) => write!(
                f,
                "{} is not root's alone (its owner, or who may write it): nothing was done. \
                 Find out who changed it",
                path.display()
            ),
            Self::NoGroup(group) => write!(
                f,
                "the group {group} is not in /etc/group: run systemd-sysusers, as the package \
                 does, and try again"
            ),
            Self::Link(path) => write!(
                f,
                "{} is a symbolic link or is reached through one, or is neither a file nor a \
                 folder: nothing is changed there",
                path.display()
            ),
            Self::Record(path, why) => write!(
                f,
                "{}: {why}. Remove it to take the grant away without it: what the group of the \
                 service holds goes back to root's group and loses the group's right to write",
                path.display()
            ),
            Self::TooMany(path) => write!(
                f,
                "{} has more entries than a grant is given",
                path.display()
            ),
            Self::Io { path, error } => write!(f, "{}: {error}", path.display()),
            Self::NotApplied { why, undone: true } => write!(
                f,
                "systemd-tmpfiles did not apply the rules ({why}): the grant was taken away again"
            ),
            Self::NotApplied { why, undone: false } => write!(
                f,
                "systemd-tmpfiles did not apply the rules ({why}), and the grant could not be \
                 taken away again: run disable for it"
            ),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use rustix::io::Errno;

    use super::*;

    #[test]
    fn a_link_on_the_way_is_said_as_a_link_and_anything_else_as_it_is() {
        let link = Error::at("/etc/group")(io::Error::from(Errno::LOOP));
        assert!(matches!(&link, Error::Link(path) if path.to_str() == Some("/etc/group")));
        let denied = Error::at("/etc/group")(io::Error::from(Errno::ACCESS));
        assert!(matches!(
            &denied,
            Error::Io { path, error }
                if path.to_str() == Some("/etc/group")
                    && error.kind() == io::ErrorKind::PermissionDenied
        ));
    }

    #[test]
    fn every_error_names_what_it_is_about_and_what_to_do() {
        let cases = [
            (
                Error::Rules {
                    file: "/g/groupd.conf".into(),
                    fault: Fault::Kind(3),
                },
                ["/g/groupd.conf", "line 3", "install it again"],
            ),
            (
                Error::Untrusted("/g/x".into()),
                ["/g/x", "not root's alone", "who changed it"],
            ),
            (
                Error::NoGroup("sysdeck-net".into()),
                ["sysdeck-net", "/etc/group", "systemd-sysusers"],
            ),
            (
                Error::Link("/etc/group".into()),
                ["/etc/group", "symbolic link", "nothing is changed"],
            ),
            (
                Error::Record("/s/groupd.before".into(), "its last line is cut"),
                ["/s/groupd.before", "its last line is cut", "Remove it"],
            ),
            (
                Error::TooMany("/etc/yum.repos.d".into()),
                ["/etc/yum.repos.d", "more entries", "grant"],
            ),
            (
                Error::Io {
                    path: "/etc/x".into(),
                    error: io::Error::other("boom"),
                },
                ["/etc/x", "boom", ""],
            ),
            (
                Error::NotApplied {
                    why: "it ended 73".into(),
                    undone: true,
                },
                ["it ended 73", "was taken away again", "systemd-tmpfiles"],
            ),
            (
                Error::NotApplied {
                    why: "it ended 73".into(),
                    undone: false,
                },
                ["it ended 73", "could not be taken away", "run disable"],
            ),
        ];
        for (error, words) in cases {
            let said = error.to_string();
            for word in words {
                assert!(said.contains(word), "{said:?} lacks {word:?}");
            }
        }
    }
}
