use super::*;
use crate::screens::testing::desk_screen;

fn plain(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

fn with(hdr: Option<Status>) -> Screen {
    Screen {
        hdr,
        ..desk_screen()
    }
}

#[test]
fn only_a_monitor_in_hdr_or_refused_says_a_word_about_it() {
    assert_eq!(hdr_label(Status::Sdr), None);
    assert_eq!(hdr_label(Status::Hdr).as_deref(), Some("HDR"));
    let test = hdr_label(Status::Refused(Reason::Test)).unwrap();
    let modeset = hdr_label(Status::Refused(Reason::Modeset)).unwrap();
    assert!(test.starts_with("HDR refused"));
    assert!(modeset.starts_with("HDR refused"));
    assert_ne!(test, modeset);
}

#[test]
fn the_row_of_a_monitor_ends_with_its_hdr_when_it_has_one() {
    let sdr = summary(&with(None));
    assert!(!sdr.contains("HDR"), "{sdr}");
    assert_eq!(summary(&with(Some(Status::Sdr))), sdr);
    assert_eq!(summary(&with(Some(Status::Hdr))), format!("{sdr}  HDR"));
    let refused = summary(&with(Some(Status::Refused(Reason::Modeset))));
    assert!(
        refused.starts_with(&sdr) && refused.contains("HDR refused"),
        "{refused}"
    );
}

#[test]
fn a_monitor_that_is_off_says_it_is_off_and_nothing_of_hdr() {
    let mut screen = with(Some(Status::Hdr));
    screen.now.on = false;
    assert_eq!(summary(&screen), "Off");
}

#[test]
fn the_row_shows_it() {
    let line = row(&with(Some(Status::Hdr)), false);
    assert!(plain(&line).ends_with("HDR"), "{}", plain(&line));
}
