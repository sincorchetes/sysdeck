use super::*;

fn lines(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| (*t).to_owned()).collect()
}

const CALENDAR: &str =
    "calendar vg0/data state=current late=no ok=1700000000 failed=- last=1700000000 next=3600";

#[test]
fn a_volume_with_its_calendar_is_one_row_with_every_field() {
    let report = parse(&lines(&["volume vg0/data", CALENDAR]));
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].name, "vg0/data");
    assert_eq!(
        report.rows[0].calendar,
        Some(Calendar {
            standing: Standing::Current,
            late: None,
            ok: Some(1_700_000_000),
            failed: None,
            last: Some(1_700_000_000),
            next: Some(Next::In(3600)),
        })
    );
    assert_eq!((report.ignored, report.truncated), (0, false));
}

#[test]
fn each_word_of_the_state_is_its_own_and_pin_error_is_not_offline_or_unknown() {
    for (word, standing) in [
        ("new", Standing::New),
        ("current", Standing::Current),
        ("offline", Standing::Offline),
        ("busy", Standing::Busy),
        ("failing", Standing::Failing),
        ("pin-error", Standing::PinError),
    ] {
        let line = format!("calendar vg/lv state={word} late=no ok=- failed=- last=- next=now");
        let report = parse(&[line]);
        assert_eq!(
            report.rows[0].calendar.unwrap().standing,
            standing,
            "{word}"
        );
        assert_eq!(report.rows[0].calendar.unwrap().next, Some(Next::Now));
    }
    let report = parse(&lines(&[
        "calendar vg/lv state=weird late=no ok=- failed=- last=- next=now",
    ]));
    assert_eq!(report.rows[0].calendar.unwrap().standing, Standing::Unknown);
}

#[test]
fn offline_and_late_at_once_are_both_said() {
    let report = parse(&lines(&[
        "calendar vg/lv state=offline late=43200 ok=1 failed=- last=2 next=now",
    ]));
    let calendar = report.rows[0].calendar.unwrap();
    assert_eq!(
        (calendar.standing, calendar.late),
        (Standing::Offline, Some(43_200))
    );
}

#[test]
fn a_record_that_cannot_be_read_does_not_hide_the_others() {
    let report = parse(&lines(&[
        "volume vg/a",
        "volume vg/b",
        "calendar vg/a state=unreadable",
        CALENDAR,
    ]));
    assert_eq!(report.rows.len(), 3, "vg/b has no calendar line of its own");
    assert_eq!(
        report.rows[0].calendar.unwrap().standing,
        Standing::Unreadable
    );
    assert_eq!(report.rows[0].calendar.unwrap().next, None);
    assert_eq!(report.rows[1].calendar, None);
    assert_eq!(report.rows[2].name, "vg0/data");
}

#[test]
fn a_profile_that_cannot_be_used_is_said_and_the_volumes_stay() {
    let report = parse(&lines(&["volume vg/a", "calendar unavailable profile"]));
    assert!(report.profile_unavailable);
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].calendar, None);
    assert_eq!(report.ignored, 0);
}

#[test]
fn the_runs_that_a_crash_left_are_counted_by_how_they_are() {
    let report = parse(&lines(&[
        "run 00000000000000a1 alive",
        "run 00000000000000a2 left",
        "run 00000000000000a3 left",
        "run 00000000000000a4 unknown",
    ]));
    assert_eq!(
        report.runs,
        Runs {
            alive: 1,
            left: 2,
            unknown: 1
        }
    );
}

#[test]
fn what_is_not_a_line_is_counted_and_the_rest_is_read() {
    let bad = [
        "",
        "nonsense",
        "volume",
        "volume ../etc",
        "volume vg0",
        "volume vg0/data/extra",
        "volume vg0/da ta",
        "volume ./data",
        "volume vg/..",
        "volume -vg/data",
        "calendar vg/lv",
        "calendar vg/lv state=current",
        "calendar vg/lv state=current late=x ok=- failed=- last=- next=now",
        "calendar vg/lv state=current late=no ok=- failed=- last=- next=soon",
        "calendar vg/lv state=current late=no ok=-1 failed=- last=- next=now",
        "calendar vg/lv late=no state=current ok=- failed=- last=- next=now",
        "calendar vg/lv state=current late=no ok=- failed=- last=- next=now extra=1",
        "calendar vg/lv state=unreadable extra=1",
        "calendar unavailable something",
        "run 123 alive",
        "run 00000000000000a1 flying",
        "run 00000000000000a1",
        "volume vg/a\u{1b}[31m",
    ];
    let mut all: Vec<String> = bad.iter().map(|b| (*b).to_owned()).collect();
    all.push("volume vg/ok".into());
    let report = parse(&all);
    assert_eq!(report.ignored as usize, bad.len(), "{report:?}");
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].name, "vg/ok");
}

#[test]
fn a_number_that_does_not_fit_or_is_too_long_is_not_a_number() {
    let big = "9".repeat(21);
    let line = format!("calendar vg/lv state=current late={big} ok=- failed=- last=- next=now");
    assert_eq!(parse(&[line]).ignored, 1);
    let max = format!(
        "calendar vg/lv state=current late=no ok={} failed=- last=- next=now",
        u64::MAX
    );
    assert_eq!(parse(&[max]).rows[0].calendar.unwrap().ok, Some(u64::MAX));
    let over =
        "calendar vg/lv state=current late=no ok=18446744073709551616 failed=- last=- next=now";
    assert_eq!(
        parse(&lines(&[over])).ignored,
        1,
        "one more than the largest"
    );
}

#[test]
fn only_so_many_lines_are_read_and_it_says_when_there_were_more() {
    let many: Vec<String> = (0..MOST_LINES + 5)
        .map(|n| format!("volume vg/v{n}"))
        .collect();
    let report = parse(&many);
    assert_eq!(report.rows.len(), MOST_LINES);
    assert!(report.truncated);
    let exact: Vec<String> = (0..MOST_LINES).map(|n| format!("volume vg/v{n}")).collect();
    let report = parse(&exact);
    assert_eq!((report.rows.len(), report.truncated), (MOST_LINES, false));
}

#[test]
fn a_line_is_read_up_to_its_length_and_no_further() {
    let name = "a".repeat(128);
    let fits = format!("volume {name}/{name}");
    assert!(fits.len() <= MOST_LINE);
    assert_eq!(parse(&[fits]).rows.len(), 1);
    let long = format!("volume vg/{}", "a".repeat(MOST_LINE));
    assert_eq!(parse(&[long]).ignored, 1);
    let edge = format!("volume vg/{}", "a".repeat(MOST_LINE - "volume vg/".len()));
    assert_eq!(edge.len(), MOST_LINE);
    assert_eq!(
        parse(&[edge]).ignored,
        1,
        "a name is at most 127 characters"
    );
}

#[test]
fn a_calendar_line_for_a_volume_that_is_not_listed_is_a_row_too() {
    let report = parse(&lines(&["volume vg/a", CALENDAR]));
    assert_eq!(report.rows.len(), 2);
}

#[test]
fn every_standing_has_a_key() {
    for standing in [
        Standing::New,
        Standing::Current,
        Standing::Offline,
        Standing::Busy,
        Standing::Failing,
        Standing::PinError,
        Standing::Unreadable,
        Standing::Unknown,
    ] {
        assert!(!standing.key().is_empty());
    }
    assert_eq!(Standing::PinError.key(), "pin_error");
}

#[test]
fn a_number_is_digits_and_nothing_else_and_not_more_than_20() {
    let with = |late: &str| {
        format!("calendar vg/lv state=current late={late} ok=- failed=- last=- next=now")
    };
    for bad in ["+5", "", "000000000000000000001", "5x", " 5"] {
        assert_eq!(parse(&[with(bad)]).ignored, 1, "{bad:?}");
    }
    for good in ["0", "5", "00000000000000000005", "18446744073709551615"] {
        assert_eq!(parse(&[with(good)]).ignored, 0, "{good:?}");
    }
}

#[test]
fn a_line_with_a_control_character_is_not_read_even_if_the_rest_would_be() {
    let tabbed =
        "calendar vg/lv state=current\tlate=no\tok=-\tfailed=-\tlast=-\tnext=now".to_owned();
    assert_eq!(parse(&[tabbed]).ignored, 1);
    let spaced = "calendar vg/lv state=current late=no ok=- failed=- last=- next=now".to_owned();
    assert_eq!(parse(&[spaced]).ignored, 0);
}

#[test]
fn a_line_is_read_to_512_bytes_and_not_one_more() {
    let base = "calendar vg/lv state=current late=no ok=- failed=- last=- next=now";
    let padded = |total: usize| {
        let (head, tail) = base.split_once("late=").unwrap();
        format!("{head}{}late={tail}", " ".repeat(total - base.len()))
    };
    assert_eq!(padded(MOST_LINE).len(), MOST_LINE);
    assert_eq!(parse(&[padded(MOST_LINE)]).ignored, 0, "512 is read");
    assert_eq!(parse(&[padded(MOST_LINE + 1)]).ignored, 1, "513 is not");
    assert_eq!(parse(&[padded(MOST_LINE + 90)]).ignored, 1);
}

#[test]
fn a_dataset_is_a_row_like_a_volume_with_its_prefix() {
    let report = parse(&lines(&[
        "volume vg0/data",
        "volume zfs:tank/home",
        "calendar zfs:tank/home state=offline late=7200 ok=1 failed=- last=2 next=now",
        CALENDAR,
    ]));
    assert_eq!(report.rows.len(), 2);
    assert_eq!(report.rows[1].name, "zfs:tank/home");
    let zfs = report.rows[1].calendar.unwrap();
    assert_eq!((zfs.standing, zfs.late), (Standing::Offline, Some(7200)));
    assert_eq!(report.rows[0].calendar.unwrap().standing, Standing::Current);
    assert_eq!(report.ignored, 0);
}

#[test]
fn what_is_not_a_dataset_is_not_a_row_whatever_the_line_says() {
    for bad in [
        "volume zfs:",
        "volume zfs:tank/da ta",
        "volume zfs:tank@snap",
        "volume zfs:tank#mark",
        "volume zfs:-tank",
        "volume zfs:tank//a",
        "volume ZFS:tank",
        "calendar zfs:tank/a@b state=current late=no ok=- failed=- last=- next=now",
        "calendar zfs: state=unreadable",
    ] {
        let report = parse(&lines(&[bad]));
        assert_eq!((report.rows.len(), report.ignored), (0, 1), "{bad:?}");
    }
}
