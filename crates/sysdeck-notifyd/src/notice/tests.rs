use zbus::Variant;

use super::*;

fn hints(pairs: &[(&str, Variant<'static>)]) -> HashMap<String, OwnedVariant> {
    pairs
        .iter()
        .map(|(key, value)| {
            let value = OwnedVariant::try_from(value.try_clone().unwrap()).unwrap();
            ((*key).to_owned(), value)
        })
        .collect()
}

fn plain(expire: i32, pairs: &[(&str, Variant<'static>)]) -> Notice {
    notice("app", "summary", "body", &[], &hints(pairs), expire)
}

#[test]
fn how_long_it_stays_follows_what_it_says_and_how_urgent_it_is() {
    assert_eq!(plain(-1, &[]).lasts, Some(USUAL));
    assert_eq!(plain(-1, &[("urgency", Variant::U8(0))]).lasts, Some(SHORT));
    assert_eq!(plain(0, &[]).lasts, None);
    assert_eq!(plain(2500, &[]).lasts, Some(Duration::from_millis(2500)));
    assert_eq!(plain(i32::MAX, &[]).lasts, Some(LONGEST));
    let critical = plain(1000, &[("urgency", Variant::U8(2))]);
    assert_eq!(critical.urgency, Urgency::Critical);
    assert_eq!(critical.lasts, None);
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
        notice("", "", "", &actions, &HashMap::new(), -1).clickable
    };
    assert!(clickable(&["default", "Open"]));
    assert!(clickable(&["reply", "Reply", "default", "Open"]));
    assert!(!clickable(&["reply", "default"]));
    assert!(!clickable(&[]));
}

#[test]
fn what_comes_from_outside_is_cut_and_has_nothing_hidden() {
    let long = "x".repeat(1000);
    let shown = notice(&long, &long, &long, &[], &HashMap::new(), -1);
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
