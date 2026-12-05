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

#[test]
fn this_boot_is_the_one_that_wrote_the_newest_entry() {
    let journal = Written::new("boots");
    journal.write(BOOT_OLD, &[("old", "6", "a.service", 1)]);
    journal.write(BOOT_NEW, &[("new", "6", "a.service", 100)]);
    let disk = journal.disk();
    let this = Filter {
        boot: Boot::Current,
        ..everything()
    };
    assert_eq!(
        messages(&disk.newest(&this, journal.now()).unwrap().entries),
        ["new"]
    );
    assert_eq!(
        messages(&disk.newest(&everything(), journal.now()).unwrap().entries),
        ["old", "new"]
    );
}

#[test]
fn how_far_back_is_counted_from_now() {
    let journal = Written::new("window");
    journal.write(
        BOOT_NEW,
        &[
            ("long ago", "6", "a.service", 0),
            ("recent", "6", "a.service", 590),
        ],
    );
    let filter = Filter {
        window: Window::Hour,
        ..everything()
    };
    let two_hours_later = journal.now() + 7_200_000_000;
    assert!(
        journal
            .disk()
            .newest(&filter, two_hours_later)
            .unwrap()
            .entries
            .is_empty()
    );
    let soon_after = journal.disk().newest(&filter, journal.now()).unwrap();
    assert_eq!(messages(&soon_after.entries), ["long ago", "recent"]);
}

#[test]
fn a_text_is_searched_in_the_messages_whatever_the_case() {
    let journal = Written::new("search");
    journal.write(
        BOOT_NEW,
        &[
            ("Connection refused by peer", "4", "a.service", 1),
            ("all is well", "6", "a.service", 2),
            ("connection reset", "4", "a.service", 3),
        ],
    );
    let filter = Filter {
        text: Some("CONNECTION".into()),
        ..everything()
    };
    let page = journal.disk().newest(&filter, journal.now()).unwrap();
    assert_eq!(
        messages(&page.entries),
        ["Connection refused by peer", "connection reset"]
    );
    assert!(page.exhausted && page.searched_to.is_none());
}

#[test]
fn a_search_that_has_looked_at_as_much_as_it_may_says_where_it_stopped() {
    let journal = Written::new("bounded");
    let entries: Vec<(String, u64)> = (0..30).map(|n| (format!("noise {n}"), n)).collect();
    let refs: Vec<(&str, &str, &str, u64)> = entries
        .iter()
        .map(|(m, n)| (m.as_str(), "6", "a.service", *n))
        .collect();
    journal.write(BOOT_NEW, &refs);
    let filter = Filter {
        text: Some("not there".into()),
        ..everything()
    };
    let page = journal
        .disk()
        .with_search_looks(10)
        .newest(&filter, journal.now())
        .unwrap();
    assert!(page.entries.is_empty());
    assert!(!page.exhausted, "it did not reach the start");
    assert_eq!(
        page.searched_to,
        Some(journal.at(20)),
        "the tenth newest of thirty"
    );
}

#[test]
fn a_page_is_the_newest_four_hundred_and_the_rest_is_asked_older_with_no_gap_and_no_repeat() {
    let journal = Written::new("paging");
    let total = PAGE + 70;
    let messages_all: Vec<String> = (0..total).map(|n| format!("entry {n:04}")).collect();
    let entries: Vec<(&str, &str, &str, u64)> = messages_all
        .iter()
        .enumerate()
        .map(|(n, m)| (m.as_str(), "6", "a.service", (n / 3) as u64))
        .collect();
    journal.write(BOOT_NEW, &entries);
    let disk = journal.disk();
    let first = disk.newest(&everything(), journal.now()).unwrap();
    assert_eq!(first.entries.len(), PAGE);
    assert!(!first.exhausted);
    assert_eq!(
        first.entries.last().unwrap().message,
        format!("entry {:04}", total - 1)
    );
    let second = disk
        .older(&everything(), &first.entries[0].position, journal.now())
        .unwrap();
    assert_eq!(second.entries.len(), 70);
    assert!(second.exhausted);
    let mut all: Vec<&str> = messages(&second.entries);
    all.extend(messages(&first.entries));
    let wanted: Vec<&str> = messages_all.iter().map(String::as_str).collect();
    assert_eq!(
        all, wanted,
        "three entries share each moment, and none is lost or repeated"
    );
}

#[test]
fn what_was_written_after_an_entry_is_asked_oldest_first() {
    let journal = Written::new("after");
    journal.write(
        BOOT_NEW,
        &[("one", "6", "a.service", 1), ("two", "6", "a.service", 2)],
    );
    let disk = journal.disk();
    let shown = disk.newest(&everything(), journal.now()).unwrap();
    let last = shown.entries.last().unwrap().position.clone();
    assert!(disk.after(&everything(), &last).unwrap().is_empty());
    journal.write(
        BOOT_NEW,
        &[
            ("three", "6", "a.service", 3),
            ("four", "3", "a.service", 4),
        ],
    );
    assert_eq!(
        messages(&disk.after(&everything(), &last).unwrap()),
        ["three", "four"]
    );
    let errors = Filter {
        level: Level::Error,
        ..everything()
    };
    assert_eq!(messages(&disk.after(&errors, &last).unwrap()), ["four"]);
}

#[test]
fn what_a_program_logs_is_cleaned_and_cut() {
    let journal = Written::new("hostile");
    let long = "x".repeat(MAX_MESSAGE * 3);
    journal.write(
        BOOT_NEW,
        &[
            (
                "\u{1b}[2J\u{1b}[31mred\u{1b}[0m\u{7} text\u{1b}]0;title\u{7}",
                "6",
                "a.service",
                1,
            ),
            (long.as_str(), "6", "a.service", 2),
        ],
    );
    let page = journal.disk().newest(&everything(), journal.now()).unwrap();
    assert_eq!(page.entries[0].message, "red\u{fffd} text");
    assert_eq!(page.entries[1].message.chars().count(), MAX_MESSAGE);
    assert!(page.entries.iter().all(|e| e.fields.len() <= MAX_FIELDS));
}

#[test]
fn a_folder_with_no_journal_is_not_a_journal_this_user_can_read() {
    let empty = Written::new("empty");
    let error = empty.disk().newest(&everything(), empty.now()).unwrap_err();
    assert!(
        matches!(error, Trouble::Unreadable | Trouble::Other(_)),
        "{error:?}"
    );
    let nowhere = Disk::in_dir(empty.dir.join("nowhere"));
    assert!(nowhere.newest(&everything(), empty.now()).is_err());
}

#[test]
fn a_range_of_dates_replaces_how_far_back_and_an_export_has_what_passes_oldest_first() {
    let journal = Written::new("range");
    journal.write(
        BOOT_NEW,
        &[
            ("before", "6", "a.service", 1),
            ("inside", "3", "a.service", 10),
            ("other", "6", "b.service", 11),
            ("after", "6", "a.service", 30),
        ],
    );
    let disk = journal.disk();
    let filter = Filter {
        range: crate::range::Range {
            since: Some(journal.at(5)),
            until: Some(journal.at(20)),
        },
        ..everything()
    };
    let page = disk.newest(&filter, journal.now()).unwrap();
    assert_eq!(messages(&page.entries), ["inside", "other"]);
    let older = disk
        .older(&filter, &page.entries[1].position, journal.now())
        .unwrap();
    assert_eq!(messages(&older.entries), ["inside"]);
    let one_unit = Filter {
        unit: Some("a.service".into()),
        level: Level::Info,
        ..everything()
    };
    let read = disk.lines(&one_unit, journal.now()).unwrap();
    assert!(!read.cut);
    let said: Vec<&str> = read
        .lines
        .iter()
        .filter_map(|l| l.rsplit(": ").next())
        .collect();
    assert_eq!(said, ["before", "inside", "after"]);
}
