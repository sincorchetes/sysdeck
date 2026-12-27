use sysdeck_testutil::TempDir;
use zbus::Variant;

use super::*;

#[test]
fn the_file_of_the_user_sets_the_timing_and_no_file_is_the_defaults() {
    let dir = TempDir::new("notifyd-timing");
    let path = dir.path().join("config.toml");
    std::fs::write(
        &path,
        "[notifications]\ntimeout = 20\nsticky_timeout = 100\n",
    )
    .unwrap();
    let chosen = Timing::from_store(Some(&Store::at(path)));
    assert_eq!(chosen.usual, Duration::from_secs(20));
    assert_eq!(chosen.sticky, Some(Duration::from_secs(100)));
    assert_eq!(Timing::from_store(None), Timing::default());
}

fn hints(pairs: &[(&str, Variant<'static>)]) -> HashMap<String, OwnedVariant> {
    pairs
        .iter()
        .map(|(key, value)| {
            let value = OwnedVariant::try_from(value.try_clone().unwrap()).unwrap();
            ((*key).to_owned(), value)
        })
        .collect()
}

const SIX: Duration = Duration::from_secs(6);
const THIRTY: Duration = Duration::from_secs(30);

fn timed(expire: i32, pairs: &[(&str, Variant<'static>)], timing: Timing) -> Notice {
    notice("app", "summary", "body", &[], &hints(pairs), expire, timing)
}

fn plain(expire: i32, pairs: &[(&str, Variant<'static>)]) -> Notice {
    timed(expire, pairs, Timing::default())
}

#[test]
fn nothing_chosen_is_six_seconds_and_thirty_for_what_would_stay() {
    assert_eq!(
        Timing::default(),
        Timing {
            usual: SIX,
            sticky: Some(THIRTY)
        }
    );
}

#[test]
fn how_long_it_stays_follows_what_it_says_and_how_urgent_it_is() {
    assert_eq!(plain(-1, &[]).lasts, Some(SIX));
    assert_eq!(plain(-1, &[("urgency", Variant::U8(0))]).lasts, Some(SHORT));
    assert_eq!(plain(2500, &[]).lasts, Some(Duration::from_millis(2500)));
    assert_eq!(plain(i32::MAX, &[]).lasts, Some(LONGEST));
    let critical = plain(1000, &[("urgency", Variant::U8(2))]);
    assert_eq!(critical.urgency, Urgency::Critical);
    assert_eq!(critical.lasts, Some(THIRTY), "it goes, if not clicked");
    assert_eq!(plain(0, &[]).lasts, Some(THIRTY), "so does one with no end");
}

#[test]
fn what_the_user_chose_is_the_time_of_the_usual_and_of_the_sticky() {
    let timing = Timing {
        usual: Duration::from_secs(10),
        sticky: Some(Duration::from_secs(90)),
    };
    assert_eq!(timed(-1, &[], timing).lasts, Some(Duration::from_secs(10)));
    let low = [("urgency", Variant::U8(0))];
    assert_eq!(timed(-1, &low, timing).lasts, Some(SHORT), "low is short");
    let short = Timing {
        usual: Duration::from_secs(2),
        ..timing
    };
    assert_eq!(timed(-1, &low, short).lasts, Some(Duration::from_secs(2)));
    let critical = [("urgency", Variant::U8(2))];
    assert_eq!(
        timed(-1, &critical, timing).lasts,
        Some(Duration::from_secs(90))
    );
    assert_eq!(timed(0, &[], timing).lasts, Some(Duration::from_secs(90)));
    // What the program asks for in milliseconds is what it gets.
    assert_eq!(
        timed(2500, &[], timing).lasts,
        Some(Duration::from_millis(2500))
    );
}

#[test]
fn a_sticky_time_of_none_keeps_it_until_it_is_clicked() {
    let forever = Timing {
        usual: SIX,
        sticky: None,
    };
    assert_eq!(timed(0, &[], forever).lasts, None);
    assert_eq!(
        timed(-1, &[("urgency", Variant::U8(2))], forever).lasts,
        None
    );
    assert_eq!(timed(-1, &[], forever).lasts, Some(SIX));
}

#[test]
fn the_timing_comes_from_the_settings_of_the_user() {
    let settings = NotificationSettings {
        timeout: Some(12),
        sticky_timeout: Some(0),
    };
    assert_eq!(
        Timing::of(&settings),
        Timing {
            usual: Duration::from_secs(12),
            sticky: None
        }
    );
    let sticky = NotificationSettings {
        timeout: None,
        sticky_timeout: Some(45),
    };
    assert_eq!(Timing::of(&sticky).sticky, Some(Duration::from_secs(45)));
    assert_eq!(Timing::of(&sticky).usual, SIX);
}

#[test]
fn a_level_is_a_percent_and_a_passing_one_is_brief() {
    let volume = plain(
        -1,
        &[
            ("value", Variant::I32(140)),
            ("x-canonical-private-synchronous", Variant::from("volume")),
        ],
    );
    assert_eq!((volume.level, volume.passing), (Some(100), true));
    assert_eq!(volume.lasts, Some(BRIEF));
    assert_eq!(plain(-1, &[("value", Variant::I32(-5))]).level, Some(0));
    let ordinary = plain(-1, &[]);
    assert_eq!((ordinary.level, ordinary.passing), (None, false));
}

#[test]
fn only_a_default_action_makes_it_clickable() {
    let clickable = |actions: &[&str]| {
        let actions: Vec<String> = actions.iter().map(ToString::to_string).collect();
        notice("", "", "", &actions, &HashMap::new(), -1, Timing::default()).clickable
    };
    assert!(clickable(&["default", "Open"]));
    assert!(clickable(&["reply", "Reply", "default", "Open"]));
    assert!(!clickable(&["reply", "default"]));
    assert!(!clickable(&[]));
}

#[test]
fn what_comes_from_outside_is_cut_and_has_nothing_hidden() {
    let long = "x".repeat(1000);
    let shown = notice(
        &long,
        &long,
        &long,
        &[],
        &HashMap::new(),
        -1,
        Timing::default(),
    );
    assert_eq!(shown.app.chars().count(), MOST_APP);
    assert_eq!(shown.summary.chars().count(), MOST_SUMMARY);
    assert_eq!(shown.body.chars().count(), MOST_BODY);
    assert_eq!(clean("a\u{1b}[31m\tb\nc\u{202e}d", 99), "a[31m b\ncd");
}

#[test]
fn tags_are_taken_out_and_a_lone_sign_is_left() {
    assert_eq!(
        without_markup("<b>bold</b> <a href=\"x\">link</a>"),
        "bold link"
    );
    assert_eq!(without_markup("2 < 3 > 1"), "2 < 3 > 1");
    assert_eq!(without_markup("a <br/> b <unclosed"), "a  b <unclosed");
    assert_eq!(
        without_markup("&lt;b&gt; &amp;lt; &quot;&apos;"),
        "<b> &lt; \"'"
    );
}

#[test]
fn many_signs_that_nothing_closes_are_all_left_and_take_no_time() {
    let body = "<a".repeat(2 * 1024 * 1024);
    let started = std::time::Instant::now();
    assert_eq!(without_markup(&body), body);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_tag_before_a_sign_that_nothing_closes_is_still_taken_out() {
    assert_eq!(without_markup("<b>x</b> <i <u"), "x <i <u");
    assert_eq!(without_markup("1 < 2 <b>x</b>"), "1 < 2 x");
}

#[test]
fn only_the_start_of_a_body_is_looked_at_and_a_character_is_never_cut() {
    assert_eq!(start_of("abc", 2), "ab");
    assert_eq!(start_of("abc", 3), "abc");
    assert_eq!(start_of("abc", 9), "abc");
    assert_eq!(start_of("añb", 2), "a");
    let long = format!("{}<b>late</b>", "x".repeat(MOST_RAW_BODY));
    let shown = notice("app", "s", &long, &[], &hints(&[]), -1, Timing::default());
    assert_eq!(shown.body, "x".repeat(MOST_BODY));
    let tagged = format!("<b>{}</b>", "y".repeat(MOST_RAW_BODY));
    let shown = notice("app", "s", &tagged, &[], &hints(&[]), -1, Timing::default());
    assert_eq!(shown.body, "y".repeat(MOST_BODY));
}
