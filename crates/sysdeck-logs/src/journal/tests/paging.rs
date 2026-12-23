use super::*;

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
