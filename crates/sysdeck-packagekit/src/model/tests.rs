use super::*;

#[test]
fn a_text_is_cleaned_of_control_characters_and_cut() {
    assert_eq!(clean("a\u{1b}[2Jb", 50, false), "a [2Jb");
    assert_eq!(clean("one\ntwo", 50, false), "one two");
    assert_eq!(clean("one\ntwo", 50, true), "one\ntwo");
    assert_eq!(clean("a\r\tb\u{7}", 50, true), "a  b ");
    assert_eq!(clean("abcdef", 3, false), "abc");
    assert_eq!(
        clean("ñandú", 3, false),
        "ñan",
        "it counts characters, not bytes"
    );
}

#[test]
fn the_numbers_of_packagekit_are_what_they_name() {
    for (number, info) in [
        (1, Info::Installed),
        (2, Info::Available),
        (3, Info::Low),
        (5, Info::Normal),
        (6, Info::Bugfix),
        (7, Info::Important),
        (8, Info::Security),
        (11, Info::Updating),
        (26, Info::Critical),
        (28, Info::Remove),
    ] {
        assert_eq!(Info::of(number), info, "{number}");
    }
    assert_eq!(Info::of(999), Info::Other(999));
}

#[test]
fn an_update_matters_more_the_worse_what_it_fixes_and_what_is_not_an_update_matters_zero() {
    let order = [
        Info::Low,
        Info::Enhancement,
        Info::Normal,
        Info::Bugfix,
        Info::Important,
        Info::Security,
        Info::Critical,
    ];
    assert!(order.windows(2).all(|w| w[0].urgency() < w[1].urgency()));
    for info in [
        Info::Installed,
        Info::Available,
        Info::Removing,
        Info::Other(3),
    ] {
        assert_eq!(info.urgency(), 0, "{info:?}");
    }
}

#[test]
fn a_package_id_has_four_plain_parts() {
    let id = PackageId::parse("powertop;1.8-1.fc8;i386;fedora").unwrap();
    assert_eq!(
        (id.name(), id.version(), id.arch(), id.source()),
        ("powertop", "1.8-1.fc8", "i386", "fedora")
    );
    assert_eq!(id.as_str(), "powertop;1.8-1.fc8;i386;fedora");
    assert_eq!(id.to_string(), id.as_str());
    // An empty version, arch or data is allowed (a package that is not installed has no data).
    assert!(PackageId::parse("a;;;").is_some());
}

#[test]
fn what_is_not_a_package_id_is_refused() {
    let long = "x".repeat(MAX_PART + 1);
    for bad in [
        "",
        "name",
        "a;b;c",
        "a;b;c;d;e",
        ";1;i386;fedora",
        "a b;1;i386;fedora",
        "a;1;i386;fe\ndora",
        "a;1;i386;fe\u{1b}dora",
        &format!("{long};1;i386;fedora"),
    ] {
        assert!(PackageId::parse(bad).is_none(), "{bad:?}");
    }
}

#[test]
fn a_restart_is_told_from_the_number_and_the_worse_one_is_the_greater() {
    assert_eq!(Restart::of(1), Restart::None);
    assert_eq!(Restart::of(2), Restart::Application);
    assert_eq!(Restart::of(3), Restart::Session);
    assert_eq!(Restart::of(5), Restart::Session);
    assert_eq!(Restart::of(4), Restart::System);
    assert_eq!(Restart::of(6), Restart::System);
    assert_eq!(Restart::of(77), Restart::None);
    assert!(Restart::None < Restart::Application);
    assert!(Restart::Application < Restart::Session);
    assert!(Restart::Session < Restart::System);
    assert_eq!(Restart::default(), Restart::None);
}

#[test]
fn how_a_transaction_ended_is_told_from_the_number() {
    assert_eq!(Exit::of(1), Exit::Success);
    assert_eq!(Exit::of(2), Exit::Failed);
    for cancelled in [3, 6, 9] {
        assert_eq!(Exit::of(cancelled), Exit::Cancelled);
    }
    assert_eq!(Exit::of(8), Exit::NeedUntrusted);
    for needs in [4, 5, 7, 10] {
        assert_eq!(Exit::of(needs), Exit::NeedsSomethingElse);
    }
    assert_eq!(Exit::of(0), Exit::Other(0));
}

#[test]
fn what_a_transaction_is_doing_is_told_from_the_number() {
    assert_eq!(Status::of(1), Status::Waiting);
    assert_eq!(Status::of(7), Status::Refreshing);
    assert_eq!(Status::of(8), Status::Downloading);
    assert_eq!(Status::of(9), Status::Installing);
    assert_eq!(Status::of(6), Status::Removing);
    assert_eq!(Status::of(10), Status::Updating);
    assert_eq!(Status::of(31), Status::WaitingForAuthorization);
    assert_eq!(Status::of(18), Status::Finished);
    assert_eq!(Status::of(500), Status::Other);
}
