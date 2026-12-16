//! A unit handed over by another panel (the Apps panel asks to see what a program wrote).

use super::*;
use crate::{
    model::{Boot, Level, Window},
    testing::{loaded, press, run, sent},
};

const UNIT: &str = "app-sysdeck-prueba-gr-fica-21415-4.service";

#[test]
fn a_unit_handed_over_is_shown_whole_from_this_boot_at_every_priority_and_followed() {
    let mut panel = loaded(run(1, 3), false);
    panel.filter.level = Level::Error;
    panel.filter.text = Some("old".into());
    panel.follow = false;
    assert!(
        panel
            .open_unit_log(UNIT)
            .is_some_and(|jobs| jobs.is_empty())
    );
    assert_eq!(panel.filter.unit.as_deref(), Some(UNIT));
    assert_eq!(
        (panel.filter.level, panel.filter.window, panel.filter.boot),
        (Level::All, Window::Forever, Boot::Current)
    );
    assert_eq!(
        panel.filter.text, None,
        "what was filtered before does not hide it"
    );
    assert!(panel.follow);
    assert!(panel.entries.is_empty() && panel.state == State::Loading);
    let requests = sent(&mut panel);
    assert!(
        matches!(&requests[..], [Request::Load { filter, follow: true, .. }] if filter.unit.as_deref() == Some(UNIT))
    );
}

#[test]
fn it_closes_what_was_open_so_the_log_is_what_is_seen() {
    let mut panel = loaded(run(1, 3), false);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.detail.is_some(), "the detail of an entry is open");
    assert!(panel.open_unit_log(UNIT).is_some());
    assert!(panel.detail.is_none() && panel.asking.is_none() && !panel.captures_text());
}

#[test]
fn a_panel_that_was_never_opened_asks_for_it_when_it_is_opened() {
    let mut panel = LogsPanel::new();
    assert!(panel.open_unit_log(UNIT).is_some());
    assert!(
        sent(&mut panel).is_empty(),
        "nothing is asked before the job exists"
    );
    assert_eq!(panel.on_open().len(), 1);
    // The request goes to the job that was just started; what is asked is the filter set.
    assert_eq!(panel.state, State::Loading);
    assert_eq!(panel.filter.unit.as_deref(), Some(UNIT));
}

#[test]
fn a_name_a_query_cannot_take_is_refused_and_changes_nothing() {
    let mut panel = loaded(run(1, 3), false);
    let before = panel.filter.clone();
    for bad in ["", "a b", "a\nb", "a;b", &"a".repeat(129), "$(x).service"] {
        assert!(panel.open_unit_log(bad).is_none(), "{bad:?}");
    }
    assert_eq!(panel.filter, before);
    assert!(sent(&mut panel).is_empty());
}
