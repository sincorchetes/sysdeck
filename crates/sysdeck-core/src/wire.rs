//! D-Bus wire format of firewall rules, shared by `sysdeckd` and its clients.
//!
//! D-Bus has no optional values, so "absent" travels as an empty string
//! (interfaces, protocol) or `0` (port, which is never a valid rule port).

use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

use crate::netfilter::{Rule, Verdict};

pub const DAEMON_NAME: &str = "org.sysdeck.Daemon1";
pub const DAEMON_PATH: &str = "/org/sysdeck/Daemon1";
pub const FIREWALL_INTERFACE: &str = "org.sysdeck.Firewall1";
pub const PROCESSES_INTERFACE: &str = "org.sysdeck.Processes1";

/// The service that signals the processes of other users. It is a service of its own,
/// with a user of its own, so that the capability it needs (`CAP_KILL`) is held by no
/// other part of sysdeck.
pub const SIGNALS_NAME: &str = "org.sysdeck.Signals1";
pub const SIGNALS_PATH: &str = "/org/sysdeck/Signals1";
pub const SIGNALS_INTERFACE: &str = "org.sysdeck.Signals1";
pub const SIGNALS_USER: &str = "sysdeck-signals";

/// The service that changes the niceness of the processes of other users, or lowers it.
/// Like the signals service it has a user of its own, so that the capability it needs
/// (`CAP_SYS_NICE`) is held by no other part of sysdeck.
pub const PRIORITY_NAME: &str = "org.sysdeck.Priority1";
pub const PRIORITY_PATH: &str = "/org/sysdeck/Priority1";
pub const PRIORITY_INTERFACE: &str = "org.sysdeck.Priority1";
pub const PRIORITY_USER: &str = "sysdeck-priority";

/// The service that applies a power profile to the CPU and the platform. It has a user of its
/// own and no capability: udev lets that user write the few files a profile sets.
pub const POWER_NAME: &str = "org.sysdeck.Power1";
pub const POWER_PATH: &str = "/org/sysdeck/Power1";
pub const POWER_INTERFACE: &str = "org.sysdeck.Power1";
pub const POWER_USER: &str = "sysdeck-power";

/// The service that holds fans at a speed, for a while at a time. A user of its own and no
/// capability: udev lets that user write the `pwmN` files of the fans, and nothing else.
pub const FANS_NAME: &str = "org.sysdeck.Fans1";
pub const FANS_PATH: &str = "/org/sysdeck/Fans1";
pub const FANS_INTERFACE: &str = "org.sysdeck.Fans1";
pub const FANS_USER: &str = "sysdeck-fan";

/// The service that sets the power limit of a graphics card. A user of its own and no
/// capability: udev lets that user write the `power1_cap` file of the cards, and nothing else.
pub const GPU_NAME: &str = "org.sysdeck.Gpu1";
pub const GPU_PATH: &str = "/org/sysdeck/Gpu1";
pub const GPU_INTERFACE: &str = "org.sysdeck.Gpu1";
pub const GPU_USER: &str = "sysdeck-gpu";

/// The service that adds and removes package repositories.
pub const REPOSITORIES_NAME: &str = "org.sysdeck.Repositories1";
pub const REPOSITORIES_PATH: &str = "/org/sysdeck/Repositories1";
pub const REPOSITORIES_USER: &str = "sysdeck-repo";

/// The service that creates and deletes groups and changes who is in them. A user of its own and
/// no capability: its group may write `/etc/group` (and `/etc/gshadow`), and nothing else.
pub const GROUPS_NAME: &str = "org.sysdeck.Groups1";
pub const GROUPS_PATH: &str = "/org/sysdeck/Groups1";
pub const GROUPS_USER: &str = "sysdeck-group";

/// The service that adds and deletes rules of ufw. No privilege of its own: a program started on
/// its socket runs ufw.
pub const UFW_NAME: &str = "org.sysdeck.Ufw1";
pub const UFW_PATH: &str = "/org/sysdeck/Ufw1";
pub const UFW_USER: &str = "sysdeck-ufw";

/// The service that lists and changes ZFS pools, datasets and snapshots. No privilege of its own:
/// a program started on its socket runs `zpool` and `zfs`.
pub const ZFS_NAME: &str = "org.sysdeck.Zfs1";
pub const ZFS_PATH: &str = "/org/sysdeck/Zfs1";
pub const ZFS_USER: &str = "sysdeck-zfs";

/// The service that writes the sysctl.d file of sysdeck, which systemd then applies.
pub const SYSCTL_NAME: &str = "org.sysdeck.Sysctl1";
pub const SYSCTL_PATH: &str = "/org/sysdeck/Sysctl1";
pub const SYSCTL_USER: &str = "sysdeck-sysctl";
pub const LOGIND_NAME: &str = "org.sysdeck.Logind1";
pub const LOGIND_PATH: &str = "/org/sysdeck/Logind1";
pub const LOGIND_USER: &str = "sysdeck-logind";
/// The service that switches SELinux between enforcing and permissive.
pub const SELINUX_NAME: &str = "org.sysdeck.Selinux1";
pub const SELINUX_PATH: &str = "/org/sysdeck/Selinux1";
pub const SELINUX_USER: &str = "sysdeck-selinux";

/// The service that changes netplan's configuration.
pub const NETWORK_NAME: &str = "org.sysdeck.Network1";
pub const NETWORK_PATH: &str = "/org/sysdeck/Network1";
pub const NETWORK_USER: &str = "sysdeck-net";

/// The system user `sysdeckd` runs as. The NixOS module creates it and the polkit
/// actions name it as their owner; tests keep the three in step.
pub const DAEMON_USER: &str = "sysdeckd";

/// Polkit action that guards `Firewall1.ListRules`; it must match `data/polkit`.
pub const ACTION_FIREWALL_READ: &str = "org.sysdeck.firewall.read";

/// Polkit action that guards `Processes1.List`, the processes of the whole machine.
pub const ACTION_PROCESSES_LIST_ALL: &str = "org.sysdeck.processes.list-all";

/// Polkit action that guards `Signals1.Send`. It always asks for the password.
pub const ACTION_PROCESSES_SIGNAL: &str = "org.sysdeck.processes.signal";

/// Polkit action that guards `Priority1.SetNice`. It always asks for the password.
pub const ACTION_PROCESSES_SET_PRIORITY: &str = "org.sysdeck.processes.set-priority";
pub const ACTION_POWER_APPLY: &str = "org.sysdeck.power.apply";
pub const ACTION_POWER_SAVING: &str = "org.sysdeck.power.saving";
pub const ACTION_POWER_CHARGE: &str = "org.sysdeck.power.charge";
pub const ACTION_FANS_CONTROL: &str = "org.sysdeck.fans.control";
pub const ACTION_GPU_POWER_CAP: &str = "org.sysdeck.gpu.power-cap";
pub const ACTION_REPOSITORIES: &str = "org.sysdeck.repositories.manage";
pub const ACTION_GROUPS: &str = "org.sysdeck.groups.manage";
pub const ACTION_UFW_READ: &str = "org.sysdeck.ufw.read";
pub const ACTION_UFW_MANAGE: &str = "org.sysdeck.ufw.manage";
pub const ACTION_ZFS_READ: &str = "org.sysdeck.zfs.read";
pub const ACTION_ZFS_MANAGE: &str = "org.sysdeck.zfs.manage";
pub const ACTION_ZFS_DESTROY: &str = "org.sysdeck.zfs.destroy";
pub const ACTION_ZFS_KEY: &str = "org.sysdeck.zfs.key";
pub const ACTION_SYSCTL: &str = "org.sysdeck.sysctl.apply";
pub const ACTION_LOGIND: &str = "org.sysdeck.logind.apply";
pub const ACTION_SELINUX_MODE: &str = "org.sysdeck.selinux.set-mode";
pub const ACTION_SELINUX_BOOLEAN: &str = "org.sysdeck.selinux.set-boolean";
pub const ACTION_NETWORK_READ: &str = "org.sysdeck.network.read";
pub const ACTION_NETWORK_MANAGE: &str = "org.sysdeck.network.manage";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RuleDto {
    /// nftables family name: `ip`, `ip6`, `inet`...
    pub family: String,
    pub table: String,
    pub chain: String,
    pub iif: String,
    pub oif: String,
    pub not_iif: String,
    pub not_oif: String,
    pub protocol: String,
    pub dport: u16,
    /// `accept`, `drop`, `reject`, `return`, `queue`, `continue` or `jump`.
    pub verdict: String,
    /// Chain name for `jump`, empty otherwise.
    pub target: String,
    pub packets: u64,
    pub bytes: u64,
}

impl From<&Rule> for RuleDto {
    fn from(rule: &Rule) -> Self {
        let (verdict, target) = match &rule.verdict {
            Verdict::Accept => ("accept", ""),
            Verdict::Drop => ("drop", ""),
            Verdict::Reject => ("reject", ""),
            Verdict::Return => ("return", ""),
            Verdict::Queue => ("queue", ""),
            Verdict::Continue => ("continue", ""),
            Verdict::Jump(chain) => ("jump", chain.as_str()),
        };
        Self {
            family: rule.family.clone(),
            table: rule.table.clone(),
            chain: rule.chain.clone(),
            iif: rule.iif.clone().unwrap_or_default(),
            oif: rule.oif.clone().unwrap_or_default(),
            not_iif: rule.not_iif.clone().unwrap_or_default(),
            not_oif: rule.not_oif.clone().unwrap_or_default(),
            protocol: rule.protocol.clone().unwrap_or_default(),
            dport: rule.dport.unwrap_or(0),
            verdict: verdict.to_owned(),
            target: target.to_owned(),
            packets: rule.packets,
            bytes: rule.bytes,
        }
    }
}

impl TryFrom<RuleDto> for Rule {
    type Error = String;

    fn try_from(dto: RuleDto) -> Result<Self, String> {
        let verdict = match dto.verdict.as_str() {
            "accept" => Verdict::Accept,
            "drop" => Verdict::Drop,
            "reject" => Verdict::Reject,
            "return" => Verdict::Return,
            "queue" => Verdict::Queue,
            "continue" => Verdict::Continue,
            "jump" => Verdict::Jump(dto.target),
            other => return Err(format!("unknown verdict: {other:?}")),
        };
        let some = |s: String| (!s.is_empty()).then_some(s);
        Ok(Rule {
            family: dto.family,
            table: dto.table,
            chain: dto.chain,
            iif: some(dto.iif),
            oif: some(dto.oif),
            not_iif: some(dto.not_iif),
            not_oif: some(dto.not_oif),
            protocol: some(dto.protocol),
            dport: (dto.dport != 0).then_some(dto.dport),
            verdict,
            packets: dto.packets,
            bytes: dto.bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_rule(verdict: Verdict) -> Rule {
        Rule {
            family: "ip6".into(),
            table: "filter".into(),
            chain: "nixos-fw".into(),
            iif: Some("tailscale0".into()),
            oif: Some("eth0".into()),
            not_iif: Some("lo".into()),
            not_oif: Some("virbr0".into()),
            protocol: Some("tcp".into()),
            dport: Some(22),
            verdict,
            packets: 7,
            bytes: 4096,
        }
    }

    fn round_trip(rule: &Rule) -> Rule {
        Rule::try_from(RuleDto::from(rule)).unwrap()
    }

    #[test]
    fn every_verdict_survives_a_round_trip() {
        for verdict in [
            Verdict::Accept,
            Verdict::Drop,
            Verdict::Reject,
            Verdict::Return,
            Verdict::Queue,
            Verdict::Continue,
            Verdict::Jump("nixos-fw-accept".into()),
        ] {
            let rule = full_rule(verdict);
            assert_eq!(round_trip(&rule), rule);
        }
    }

    #[test]
    fn absent_fields_travel_as_empty_and_come_back_as_none() {
        let rule = Rule {
            family: "ip".into(),
            table: "t".into(),
            chain: "c".into(),
            iif: None,
            oif: None,
            not_iif: None,
            not_oif: None,
            protocol: None,
            dport: None,
            verdict: Verdict::Accept,
            packets: 0,
            bytes: 0,
        };
        let dto = RuleDto::from(&rule);
        assert_eq!(
            (
                dto.iif.as_str(),
                dto.oif.as_str(),
                dto.protocol.as_str(),
                dto.dport
            ),
            ("", "", "", 0)
        );
        assert_eq!(Rule::try_from(dto).unwrap(), rule);
    }

    #[test]
    fn dto_carries_the_family_and_table() {
        let dto = RuleDto::from(&full_rule(Verdict::Accept));
        assert_eq!((dto.family.as_str(), dto.table.as_str()), ("ip6", "filter"));
    }

    #[test]
    fn dto_carries_the_verdict_and_jump_target() {
        let jump = RuleDto::from(&full_rule(Verdict::Jump("x".into())));
        assert_eq!((jump.verdict.as_str(), jump.target.as_str()), ("jump", "x"));
        let drop = RuleDto::from(&full_rule(Verdict::Drop));
        assert_eq!((drop.verdict.as_str(), drop.target.as_str()), ("drop", ""));
    }

    #[test]
    fn unknown_verdict_is_rejected() {
        let mut dto = RuleDto::from(&full_rule(Verdict::Accept));
        dto.verdict = "teleport".into();
        let err = Rule::try_from(dto).unwrap_err();
        assert!(err.contains("teleport"), "{err}");
    }
}
