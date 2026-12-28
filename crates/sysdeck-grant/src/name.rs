//! The grants there are: a closed list. A name that is not on it is refused before anything is
//! opened, so no path can be given in its place.

/// A service of sysdeck that writes files of the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    Groupd,
    Repod,
    Netd,
    Selinuxd,
    Sysctld,
    Logindd,
}

impl Grant {
    pub const ALL: [Self; 6] = [
        Self::Groupd,
        Self::Repod,
        Self::Netd,
        Self::Selinuxd,
        Self::Sysctld,
        Self::Logindd,
    ];

    /// The name that is typed, which is also the name of its file of rules.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Groupd => "groupd",
            Self::Repod => "repod",
            Self::Netd => "netd",
            Self::Selinuxd => "selinuxd",
            Self::Sysctld => "sysctld",
            Self::Logindd => "logindd",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|grant| grant.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grant_is_found_by_its_own_name_and_no_other() {
        for grant in Grant::ALL {
            assert_eq!(Grant::named(grant.name()), Some(grant));
        }
        let names: Vec<_> = Grant::ALL.iter().map(|grant| grant.name()).collect();
        assert_eq!(
            names,
            ["groupd", "repod", "netd", "selinuxd", "sysctld", "logindd"]
        );
    }

    #[test]
    fn what_is_not_a_name_of_the_list_is_no_grant() {
        for name in [
            "",
            "group",
            "Groupd",
            "groupd ",
            "../groupd",
            "/etc/shadow",
            "groupd.conf",
            "ufwd",
        ] {
            assert_eq!(Grant::named(name), None, "{name:?}");
        }
    }
}
