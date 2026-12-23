use super::*;

fn with_scheduler(unit: Option<&str>) -> PowerPanel {
    let mut panel = PowerPanel::new();
    let mut snapshot = snapshot("balanced");
    snapshot.scheduler = Some(crate::model::Scheduler {
        name: "lavd_1.1.4".into(),
        running: true,
        switch_all: Some(true),
        rejected: Some(0),
        args: Some("--autopower".into()),
        unit: unit.map(str::to_owned),
        declarative: true,
    });
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel
}

#[test]
fn r_and_x_restart_or_stop_the_unit_of_the_scheduler() {
    use sysdeck_core::dbus::UnitAction;
    let mut panel = with_scheduler(Some("scx.service"));
    press(&mut panel, KeyCode::Char('R'));
    press(&mut panel, KeyCode::Char('X'));
    assert_eq!(
        sent(&mut panel),
        [
            Command::Scheduler {
                unit: "scx.service".into(),
                action: UnitAction::Restart
            },
            Command::Scheduler {
                unit: "scx.service".into(),
                action: UnitAction::Stop
            },
        ]
    );
}

#[test]
fn without_a_unit_there_is_nothing_to_restart_and_the_panel_says_so() {
    let mut panel = with_scheduler(None);
    press(&mut panel, KeyCode::Char('R'));
    assert!(sent(&mut panel).is_empty());
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("not run by a systemd unit")
    );
    let mut bare = ready("balanced");
    press(&mut bare, KeyCode::Char('X'));
    assert!(
        sent(&mut bare).is_empty(),
        "a kernel with no sched_ext has none"
    );
}

#[test]
fn a_notice_that_there_is_no_unit_goes_when_a_reading_finds_one() {
    let mut panel = with_scheduler(None);
    press(&mut panel, KeyCode::Char('R'));
    assert!(panel.notice.is_some());
    let mut found = snapshot("balanced");
    found.scheduler = with_scheduler(Some("scx.service"))
        .snapshot()
        .and_then(|s| s.scheduler.clone());
    panel.apply(Box::new(Message::Snapshot(Ok(found))));
    assert!(panel.notice.is_none());
}
