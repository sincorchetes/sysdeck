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
    /// The files of `/sys` that udev gives as the devices appear: a power profile, savings,
    /// charge; the fans; the power limit of a graphics card (finding A-68 of the audit).
    Powerd,
    Fand,
    Gpud,
}

impl Grant {
    pub const ALL: [Self; 9] = [
        Self::Groupd,
        Self::Repod,
        Self::Netd,
        Self::Selinuxd,
        Self::Sysctld,
        Self::Logindd,
        Self::Powerd,
        Self::Fand,
        Self::Gpud,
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
            Self::Powerd => "powerd",
            Self::Fand => "fand",
            Self::Gpud => "gpud",
        }
    }

    /// The kinds of device (udev's subsystems) whose files udev gives for this grant, and only
    /// while it is on: its rules of tmpfiles are then the sign that it is. Empty for a grant
    /// whose files `systemd-tmpfiles` gives.
    pub const fn devices(self) -> &'static [&'static str] {
        match self {
            Self::Powerd => &[
                "cpu",
                "platform-profile",
                "usb",
                "scsi_host",
                "power_supply",
            ],
            Self::Fand | Self::Gpud => &["hwmon"],
            _ => &[],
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
            [
                "groupd", "repod", "netd", "selinuxd", "sysctld", "logindd", "powerd", "fand",
                "gpud"
            ]
        );
    }

    #[test]
    fn only_the_grants_of_devices_ask_udev() {
        for grant in Grant::ALL {
            let by_udev = matches!(grant, Grant::Powerd | Grant::Fand | Grant::Gpud);
            assert_eq!(!grant.devices().is_empty(), by_udev, "{grant:?}");
        }
        assert!(Grant::Powerd.devices().contains(&"power_supply"));
        assert_eq!(Grant::Gpud.devices(), ["hwmon"]);
        assert_eq!(Grant::Fand.devices(), ["hwmon"]);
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
