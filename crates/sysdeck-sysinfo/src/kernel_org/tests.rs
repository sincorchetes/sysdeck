use super::*;

/// What kernel.org sends, cut down: the three kinds of release and one at the end of its life.
const BODY: &str = r#"{
  "latest_stable": {"version": "7.3.7"},
  "releases": [
    {"moniker": "mainline", "version": "7.4-rc5", "iseol": false, "released": {"timestamp": 1795990815, "isodate": "2026-11-29"}},
    {"moniker": "stable", "version": "7.3.7", "iseol": false, "released": {"timestamp": 1796039838, "isodate": "2026-11-30"}},
    {"moniker": "stable", "version": "7.2.12", "iseol": true, "released": {"timestamp": 1790000000, "isodate": "2026-10-20"}},
    {"moniker": "longterm", "version": "6.18.66", "iseol": false, "released": {"timestamp": 1796039688, "isodate": "2026-11-30"}},
    {"moniker": "longterm", "version": "6.12.60", "iseol": false, "released": {"timestamp": 1795000000, "isodate": "2026-11-20"}},
    {"moniker": "longterm", "version": "5.15.190", "iseol": false, "released": {"timestamp": 1790000001, "isodate": "2026-10-21"}},
    {"moniker": "linux-next", "version": "next-20261130", "iseol": false, "released": {"isodate": "2026-11-30"}}
  ]
}"#;

fn releases() -> Vec<Release> {
    parse(BODY).unwrap()
}

#[test]
fn the_releases_are_read_and_what_is_not_a_release_is_left_out() {
    let list = releases();
    assert_eq!(list.len(), 6, "linux-next is not one");
    assert_eq!(list[0].moniker, Moniker::Mainline);
    assert_eq!(list[1].version, "7.3.7");
    assert_eq!(list[1].date, "2026-11-30");
    assert!(list[2].eol);
}

#[test]
fn an_answer_that_is_not_the_list_is_told() {
    for (body, why) in [
        ("<html>", "no JSON"),
        ("{}", "no list"),
        (r#"{"releases": "x"}"#, "no list"),
        (r#"{"releases": []}"#, "no release"),
        (
            r#"{"releases": [{"moniker": "stable", "version": "evil; rm"}]}"#,
            "no release",
        ),
    ] {
        let error = parse(body).unwrap_err();
        assert!(error.contains(why), "{body}: {error}");
    }
}

#[test]
fn a_version_or_date_that_has_not_their_shape_is_dropped() {
    let body = r#"{"releases": [
      {"moniker": "stable", "version": "6.1.1", "released": {"isodate": "yesterday"}},
      {"moniker": "stable", "version": "6.1.2.3.4"},
      {"moniker": "stable", "version": "6..2"},
      {"moniker": "stable", "version": "6.2-rcx"},
      {"moniker": "bogus", "version": "6.3.1"},
      {"version": "6.4.1"}
    ]}"#;
    let list = parse(body).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].version, "6.1.1");
    assert_eq!(list[0].date, "", "a date that is not one is left empty");
}

#[test]
fn only_so_many_releases_are_kept() {
    let entry = r#"{"moniker": "stable", "version": "6.1.1"}"#;
    let body = format!(r#"{{"releases": [{}]}}"#, vec![entry; 500].join(","));
    assert_eq!(parse(&body).unwrap().len(), MAX_RELEASES);
}

#[test]
fn the_numbers_at_the_start_of_a_version_are_read_whatever_follows() {
    for (text, v) in [
        ("6.18.63", (6, 18, 63)),
        ("6.18.63-xanmod1", (6, 18, 63)),
        ("6.18.63_1-lts", (6, 18, 63)),
        ("7.4", (7, 4, 0)),
        ("6.1.0-rc3", (6, 1, 0)),
    ] {
        let got = Version::parse(text).unwrap();
        assert_eq!((got.major, got.minor, got.patch), v, "{text}");
    }
    for bad in ["", "x", "6", "6.", ".6.1", "abc.1.2"] {
        assert_eq!(Version::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn the_newest_of_its_series_is_up_to_date_and_says_what_kind_it_is() {
    assert_eq!(
        compare("6.18.66", &releases()),
        Verdict::Latest(Moniker::Longterm)
    );
    assert_eq!(
        compare("7.3.7", &releases()),
        Verdict::Latest(Moniker::Stable)
    );
    assert_eq!(
        compare("6.18.66-custom", &releases()),
        Verdict::Latest(Moniker::Longterm)
    );
}

#[test]
fn an_older_release_of_a_maintained_series_is_behind_and_names_the_latest() {
    assert_eq!(
        compare("6.18.63", &releases()),
        Verdict::Behind {
            moniker: Moniker::Longterm,
            latest: "6.18.66".into()
        }
    );
}

#[test]
fn a_series_that_is_over_is_at_the_end_of_its_life_listed_or_not() {
    // Marked by kernel.org.
    assert_eq!(compare("7.2.12", &releases()), Verdict::EndOfLife);
    // Dropped from the list, between two that are kept.
    assert_eq!(compare("6.14.9", &releases()), Verdict::EndOfLife);
    // Older than every one that is kept.
    assert_eq!(compare("4.19.300", &releases()), Verdict::EndOfLife);
}

#[test]
fn a_kernel_newer_than_the_list_is_ahead_and_so_is_one_past_the_latest_of_its_series() {
    assert_eq!(compare("7.4.0-rc5", &releases()), Verdict::Ahead);
    assert_eq!(compare("7.5.1", &releases()), Verdict::Ahead);
    assert_eq!(compare("6.18.99", &releases()), Verdict::Ahead);
}

#[test]
fn a_version_that_cannot_be_understood_is_unknown() {
    assert_eq!(compare("", &releases()), Verdict::Unknown);
    assert_eq!(compare("custom", &releases()), Verdict::Unknown);
}
