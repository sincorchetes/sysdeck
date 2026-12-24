//! What `--version` says: the number, the commit the program was built from, and the commit of
//! whatever else it stands on (the compositor).

/// The number of the version, the same for every crate of the workspace.
pub const NUMBER: &str = env!("CARGO_PKG_VERSION");
/// The commit this was built from, if the build could tell.
pub const COMMIT: Option<&str> = option_env!("SYSDECK_BUILD_COMMIT");
/// What is said when it could not.
pub const UNKNOWN: &str = "unknown";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version<'a> {
    pub number: &'a str,
    pub commit: &'a str,
    /// What the program stands on, as `(name, revision)`: one line each.
    pub also: &'a [(&'a str, &'a str)],
}

impl Version<'static> {
    /// The version of this build, with nothing else the program stands on.
    pub const HERE: Self = Self {
        number: NUMBER,
        commit: match COMMIT {
            Some(commit) => commit,
            None => UNKNOWN,
        },
        also: &[],
    };
}

/// Whether the only argument is `--version` or `-V`: for a program whose options are not in a table
/// yet, which still has to answer it.
pub fn asked(args: &[std::ffi::OsString]) -> bool {
    matches!(args, [only] if only == "--version" || only == "-V")
}

impl Version<'_> {
    /// One line, for a report: `0.1.0 (a1b2c3d4), sysdeck-compositor 1e8ebfa8`.
    pub fn summary(&self) -> String {
        let mut text = format!("{} ({})", self.number, self.commit);
        for (other, revision) in self.also {
            text.push_str(&format!(", {other} {revision}"));
        }
        text
    }

    pub fn render(&self, name: &str) -> String {
        let mut text = format!("{name} {} ({})\n", self.number, self.commit);
        for (other, revision) in self.also {
            text.push_str(&format!("{other} {revision}\n"));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_is_the_name_the_number_and_the_commit() {
        let version = Version {
            number: "0.1.0",
            commit: "1e8ebfa8",
            also: &[],
        };
        assert_eq!(version.render("sysdeck"), "sysdeck 0.1.0 (1e8ebfa8)\n");
    }

    #[test]
    fn what_the_program_stands_on_has_a_line_each() {
        let version = Version {
            number: "0.1.0",
            commit: "aaaaaaaa",
            also: &[("sysdeck-compositor", "1e8ebfa8"), ("other", "unknown")],
        };
        assert_eq!(
            version.render("sysdeck-wm"),
            "sysdeck-wm 0.1.0 (aaaaaaaa)\nsysdeck-compositor 1e8ebfa8\nother unknown\n"
        );
    }

    #[test]
    fn the_summary_is_one_line_with_what_the_program_stands_on() {
        let alone = Version {
            number: "0.1.0",
            commit: "aaaaaaaa",
            also: &[],
        };
        assert_eq!(alone.summary(), "0.1.0 (aaaaaaaa)");
        let with = Version {
            also: &[("a", "1"), ("b", "2")],
            ..alone
        };
        assert_eq!(with.summary(), "0.1.0 (aaaaaaaa), a 1, b 2");
    }

    fn given(list: &[&str]) -> Vec<std::ffi::OsString> {
        list.iter().map(std::ffi::OsString::from).collect()
    }

    #[test]
    fn only_a_lone_version_flag_asks_for_the_version() {
        assert!(asked(&given(&["--version"])));
        assert!(asked(&given(&["-V"])));
        assert!(!asked(&given(&[])));
        assert!(!asked(&given(&["--version", "x"])));
        assert!(!asked(&given(&["x", "--version"])));
        assert!(!asked(&given(&["-v"])));
        assert!(!asked(&given(&["--versions"])));
    }

    #[test]
    fn this_build_has_the_number_of_the_crate_and_never_an_empty_commit() {
        assert_eq!(Version::HERE.number, env!("CARGO_PKG_VERSION"));
        assert!(!Version::HERE.commit.is_empty());
    }
}
