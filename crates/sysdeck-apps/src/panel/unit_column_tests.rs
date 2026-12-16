//! How a running unit is named in the list: what tells it apart, not what every unit has.

use super::tests::{press, screen, snapshot};
use super::*;
use crate::{job::tests_support::Fake, model::RunningUnit};

fn unit(name: &str) -> RunningUnit {
    RunningUnit {
        unit: name.into(),
        description: "Prueba gráfica".into(),
        active_state: "active".into(),
        sub_state: "running".into(),
    }
}

/// A panel with this unit as the only running one and the cursor on a favorite, so that what
/// is on the screen about the unit is its row in the list and not the detail of the cursor.
fn panel_with(unit: RunningUnit) -> AppsPanel {
    let mut snapshot = snapshot();
    snapshot.running = vec![unit];
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    press(&mut p, 'j');
    p
}

#[test]
fn the_short_name_has_neither_the_prefix_nor_the_suffix_every_unit_has() {
    assert_eq!(unit("app-sysdeck-x-1.service").short_name(), "x-1");
    assert_eq!(
        unit("app-sysdeck-prueba-grafica-21415-4.service").short_name(),
        "prueba-grafica-21415-4"
    );
    assert_eq!(unit("other.service").short_name(), "other");
    assert_eq!(unit("app-sysdeck-x").short_name(), "x");
    assert_eq!(unit("plain").short_name(), "plain");
}

#[test]
fn the_list_shows_the_process_and_the_counter_that_a_cut_name_used_to_lose() {
    let mut p = panel_with(unit("app-sysdeck-prueba-grafica-21415-4.service"));
    let out = screen(&mut p);
    assert!(out.contains("prueba-grafica-21415-4"), "{out}");
    assert!(!out.contains("app-sysdeck-prueba"), "{out}");
    assert!(!out.contains(".service"), "{out}");
}

#[test]
fn a_name_too_long_for_the_column_loses_its_beginning_and_keeps_its_end() {
    let long = format!("app-sysdeck-{}-1234567-12.service", "a".repeat(28));
    let mut p = panel_with(unit(&long));
    let out = screen(&mut p);
    assert!(out.contains("\u{2026}aaa"), "{out}");
    assert!(out.contains("a-1234567-12"), "{out}");
    assert!(!out.contains("app-sysdeck-"), "{out}");
}

#[test]
fn the_detail_still_has_the_whole_unit_name_of_the_one_under_the_cursor() {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    let mut snapshot = snapshot();
    snapshot.running = vec![unit("app-sysdeck-prueba-grafica-21415-4.service")];
    p.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    assert!(screen(&mut p).contains("app-sysdeck-prueba-grafica-21415-4.service"));
}

#[test]
fn a_unit_with_no_description_is_named_by_its_whole_name_as_before() {
    let mut no_description = unit("app-sysdeck-x-1.service");
    no_description.description = String::new();
    let mut p = panel_with(no_description);
    assert!(screen(&mut p).contains("app-sysdeck-x-1.service"));
}
