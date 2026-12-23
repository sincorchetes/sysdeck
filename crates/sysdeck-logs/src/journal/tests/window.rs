use super::*;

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
