use crate::model::Boot;
use std::path::{Path, PathBuf};

use journal_log_writer::{Config, EntryTimestamps, Log, RetentionPolicy, RotationPolicy};
use journal_registry::{Origin, Source as Kind};

use super::*;
use crate::model::{Level, Window};

const MACHINE: &str = "00112233445566778899aabbccddeeff";
const BOOT_OLD: &str = "11111111111111111111111111111111";
const BOOT_NEW: &str = "22222222222222222222222222222222";
/// How far ahead of the real clock the entries are written: the writer keeps its clock going
/// forward, so it never writes an entry in the past.
const AHEAD: u64 = 60_000_000;

/// A journal in a folder of its own, with the entries written to it.
struct Written {
    dir: PathBuf,
    /// The moment the entries are counted from, in microseconds.
    base: u64,
}

impl Written {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sysdeck-logs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let base = real_now() + AHEAD;
        Self { dir, base }
    }

    /// Writes `entries` (message, priority, unit, seconds after the base) as one boot.
    fn write(&self, boot: &str, entries: &[(&str, &str, &str, u64)]) {
        let origin = Origin {
            machine_id: Some(MACHINE.parse().unwrap()),
            namespace: None,
            source: Kind::System,
        };
        let config = Config::new(
            origin,
            RotationPolicy::default(),
            RetentionPolicy::default(),
        )
        .with_boot_id(boot.parse().unwrap());
        let mut log = Log::new(Path::new(&self.dir), config).unwrap();
        for (n, (message, priority, unit, seconds)) in entries.iter().enumerate() {
            let message = format!("MESSAGE={message}");
            let priority = format!("PRIORITY={priority}");
            let unit = format!("_SYSTEMD_UNIT={unit}");
            let fields = [
                message.as_bytes(),
                priority.as_bytes(),
                unit.as_bytes(),
                b"_PID=42",
            ];
            let time = EntryTimestamps::default()
                .with_entry_realtime_usec(self.base + seconds * 1_000_000)
                .with_entry_monotonic_usec(u64::try_from(n).unwrap() + 1);
            log.write_entry_with_timestamps(&fields, time).unwrap();
        }
        log.sync().unwrap();
    }

    /// The moment `seconds` after the base.
    fn at(&self, seconds: u64) -> u64 {
        self.base + seconds * 1_000_000
    }

    /// What the tests call "now": ten minutes after the base.
    fn now(&self) -> u64 {
        self.at(600)
    }

    fn disk(&self) -> Disk {
        Disk::in_dir(self.dir.clone())
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn messages(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.message.as_str()).collect()
}

/// The real clock, in microseconds.
fn real_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros()
        .try_into()
        .unwrap()
}

fn everything() -> Filter {
    Filter {
        level: Level::All,
        boot: Boot::All,
        window: Window::Forever,
        ..Filter::default()
    }
}

#[test]
fn the_newest_entries_come_oldest_first_with_what_each_says() {
    let journal = Written::new("basic");
    journal.write(
        BOOT_NEW,
        &[
            ("first", "6", "a.service", 1),
            ("second", "3", "b.service", 2),
            ("third", "4", "a.service", 3),
        ],
    );
    let page = journal.disk().newest(&everything(), journal.now()).unwrap();
    assert_eq!(messages(&page.entries), ["first", "second", "third"]);
    assert!(page.exhausted);
    let second = &page.entries[1];
    assert_eq!(second.priority, Priority(3));
    assert_eq!(second.source, "b.service");
    assert_eq!(second.pid, Some(42));
    assert_eq!(second.time, journal.at(2));
    assert_eq!(second.boot, BOOT_NEW);
    assert!(
        second
            .fields
            .iter()
            .any(|(k, v)| k == "MESSAGE" && v == "second")
    );
}

#[test]
fn a_priority_filter_keeps_that_level_and_worse() {
    let journal = Written::new("levels");
    let entries: Vec<(&str, &str, &str, u64)> = ["0", "1", "2", "3", "4", "5", "6", "7"]
        .iter()
        .enumerate()
        .map(|(n, p)| {
            (
                ["m0", "m1", "m2", "m3", "m4", "m5", "m6", "m7"][n],
                *p,
                "x.service",
                n as u64,
            )
        })
        .collect();
    journal.write(BOOT_NEW, &entries);
    let disk = journal.disk();
    for (level, expected) in [
        (Level::All, 8),
        (Level::Info, 7),
        (Level::Notice, 6),
        (Level::Warning, 5),
        (Level::Error, 4),
    ] {
        let filter = Filter {
            level,
            ..everything()
        };
        assert_eq!(
            disk.newest(&filter, journal.now()).unwrap().entries.len(),
            expected,
            "{level:?}"
        );
    }
}

#[test]
fn a_unit_filter_keeps_only_that_unit_and_combines_with_the_priority() {
    let journal = Written::new("units");
    journal.write(
        BOOT_NEW,
        &[
            ("a-info", "6", "a.service", 1),
            ("b-err", "3", "b.service", 2),
            ("a-err", "3", "a.service", 3),
        ],
    );
    let disk = journal.disk();
    let only_a = Filter {
        unit: Some("a.service".into()),
        ..everything()
    };
    assert_eq!(
        messages(&disk.newest(&only_a, journal.now()).unwrap().entries),
        ["a-info", "a-err"]
    );
    let a_errors = Filter {
        level: Level::Error,
        ..only_a
    };
    assert_eq!(
        messages(&disk.newest(&a_errors, journal.now()).unwrap().entries),
        ["a-err"]
    );
}

#[test]
fn the_units_listed_are_the_ones_that_wrote_under_the_filter_each_once_by_name() {
    let journal = Written::new("unit-list");
    journal.write(
        BOOT_NEW,
        &[
            ("1", "6", "b.service", 1),
            ("2", "3", "a.service", 2),
            ("3", "6", "b.service", 3),
            ("4", "6", "c.service", 4),
        ],
    );
    let disk = journal.disk();
    let all = disk.units(&everything(), journal.now()).unwrap();
    assert_eq!(all, ["a.service", "b.service", "c.service"]);
    // The unit and the text of the filter do not narrow the list, the priority does.
    let narrowed = Filter {
        unit: Some("b.service".into()),
        text: Some("nothing like it".into()),
        level: Level::Error,
        ..everything()
    };
    assert_eq!(disk.units(&narrowed, journal.now()).unwrap(), ["a.service"]);
}

mod paging;
mod window;
