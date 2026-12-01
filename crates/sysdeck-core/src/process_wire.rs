//! D-Bus wire format of the process list `sysdeckd` serves for the whole machine.
//!
//! D-Bus has no `char` and no optional values, so the state travels as a one-letter
//! string and a process outside any systemd unit has an empty `unit`.

use serde::{Deserialize, Serialize};
use zbus::zvariant::Type;

use crate::host::process::{ProcessSnapshot, RawProcess};

/// What a process shows when its state cannot be read.
const UNKNOWN_STATE: char = '?';

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ProcessDto {
    pub pid: u32,
    pub parent: u32,
    pub name: String,
    pub command: String,
    pub state: String,
    pub threads: u32,
    pub user: String,
    pub cpu_ticks: u64,
    pub start_ticks: u64,
    pub nice: i32,
    pub resident_bytes: u64,
    pub unit: String,
    pub cgroup: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SnapshotDto {
    pub processes: Vec<ProcessDto>,
    pub machine_ticks: u64,
    pub cores: u32,
}

impl From<&RawProcess> for ProcessDto {
    fn from(process: &RawProcess) -> Self {
        Self {
            pid: process.pid,
            parent: process.parent,
            name: process.name.clone(),
            command: process.command.clone(),
            state: process.state.to_string(),
            threads: process.threads,
            user: process.user.clone(),
            cpu_ticks: process.cpu_ticks,
            start_ticks: process.start_ticks,
            nice: process.nice,
            resident_bytes: process.resident_bytes,
            unit: process.unit.clone().unwrap_or_default(),
            cgroup: process.cgroup.clone(),
        }
    }
}

impl From<ProcessDto> for RawProcess {
    fn from(dto: ProcessDto) -> Self {
        Self {
            pid: dto.pid,
            parent: dto.parent,
            name: dto.name,
            command: dto.command,
            state: dto.state.chars().next().unwrap_or(UNKNOWN_STATE),
            threads: dto.threads,
            user: dto.user,
            cpu_ticks: dto.cpu_ticks,
            start_ticks: dto.start_ticks,
            nice: dto.nice,
            resident_bytes: dto.resident_bytes,
            unit: (!dto.unit.is_empty()).then_some(dto.unit),
            cgroup: dto.cgroup,
            io: None,
        }
    }
}

impl From<&ProcessSnapshot> for SnapshotDto {
    fn from(snapshot: &ProcessSnapshot) -> Self {
        Self {
            processes: snapshot.processes.iter().map(ProcessDto::from).collect(),
            machine_ticks: snapshot.machine_ticks,
            cores: u32::try_from(snapshot.cores).unwrap_or(u32::MAX),
        }
    }
}

impl From<SnapshotDto> for ProcessSnapshot {
    fn from(dto: SnapshotDto) -> Self {
        Self {
            processes: dto.processes.into_iter().map(RawProcess::from).collect(),
            machine_ticks: dto.machine_ticks,
            cores: dto.cores as usize,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process() -> RawProcess {
        RawProcess {
            pid: 42,
            parent: 1,
            name: "sshd".into(),
            command: "/usr/bin/sshd -D".into(),
            state: 'S',
            threads: 3,
            user: "root".into(),
            cpu_ticks: 700,
            start_ticks: 9000,
            nice: -5,
            resident_bytes: 4096,
            unit: Some("sshd.service".into()),
            io: None,
            cgroup: "/system.slice/sshd.service".into(),
        }
    }

    #[test]
    fn a_process_survives_the_round_trip() {
        let back = RawProcess::from(ProcessDto::from(&process()));
        assert_eq!(back, process());
    }

    #[test]
    fn a_process_outside_any_unit_travels_as_an_empty_unit() {
        let alone = RawProcess {
            unit: None,
            ..process()
        };
        let dto = ProcessDto::from(&alone);
        assert_eq!(dto.unit, "");
        assert_eq!(RawProcess::from(dto), alone);
    }

    #[test]
    fn the_state_travels_as_a_letter_and_an_empty_one_reads_as_unknown() {
        let dto = ProcessDto::from(&process());
        assert_eq!(dto.state, "S");
        let broken = ProcessDto {
            state: String::new(),
            ..dto
        };
        assert_eq!(RawProcess::from(broken).state, '?');
    }

    #[test]
    fn a_snapshot_keeps_its_processes_and_the_machine_figures() {
        let snapshot = ProcessSnapshot {
            processes: vec![
                process(),
                RawProcess {
                    pid: 7,
                    ..process()
                },
            ],
            machine_ticks: 123_456,
            cores: 8,
        };
        let dto = SnapshotDto::from(&snapshot);
        assert_eq!((dto.machine_ticks, dto.cores), (123_456, 8));
        assert_eq!(dto.processes.len(), 2);
        assert_eq!(ProcessSnapshot::from(dto), snapshot);
    }

    #[test]
    fn an_absurd_number_of_cores_saturates_instead_of_wrapping() {
        let snapshot = ProcessSnapshot {
            cores: usize::MAX,
            ..ProcessSnapshot::default()
        };
        assert_eq!(SnapshotDto::from(&snapshot).cores, u32::MAX);
    }
}
