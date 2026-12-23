use super::*;

#[test]
fn a_fan_sensor_is_the_fan_of_its_chip_and_number_and_other_sensors_are_not() {
    let mut panel = with_fan();
    assert!(panel.fan().is_none(), "a temperature");
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.fan().map(|f| f.id.as_str()), Some("nct6775:place:1"));
    press(&mut panel, KeyCode::Char('j'));
    assert!(
        panel.fan().is_none(),
        "a fan of another chip: nothing controls it"
    );
}

#[test]
fn c_on_a_fan_opens_the_box_that_takes_every_key_and_a_speed_is_sent() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.captures_text());
    type_text(&mut panel, "60%");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Speed {
            fan: "nct6775:place:1".into(),
            percent: 60
        }]
    );
}

#[test]
fn auto_gives_the_fan_back() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    type_text(&mut panel, "auto");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Release {
            fan: "nct6775:place:1".into()
        }]
    );
}

#[test]
fn a_speed_out_of_range_or_not_a_number_is_told_and_nothing_is_sent() {
    for bad in ["24", "101", "0", "fast", "-5", "60.5"] {
        let mut panel = with_fan();
        press(&mut panel, KeyCode::Char('j'));
        press(&mut panel, KeyCode::Char('c'));
        type_text(&mut panel, bad);
        press(&mut panel, KeyCode::Enter);
        assert!(sent(&mut panel).is_empty(), "{bad}");
        assert!(
            panel.notice.as_ref().unwrap().0.contains("25 to 100"),
            "{bad}"
        );
    }
}

#[test]
fn c_on_something_that_is_no_fan_to_control_says_so_and_escape_gives_up_the_box() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('c'));
    assert!(!panel.captures_text());
    assert!(panel.notice.as_ref().unwrap().0.contains("not a fan"));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('c'));
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn the_answer_of_the_job_is_shown_and_a_new_key_clears_it() {
    let mut panel = with_fan();
    panel.apply(Box::new(Message::Done(Ok(()))));
    assert_eq!(panel.notice, Some(("Done".into(), true)));
    panel.apply(Box::new(Message::Done(
        Err("the machine is too hot".into()),
    )));
    assert!(
        !panel.notice.as_ref().unwrap().1 && panel.notice.as_ref().unwrap().0.contains("too hot")
    );
    press(&mut panel, KeyCode::Char('j'));
    assert!(panel.notice.is_none());
}

#[test]
fn a_full_queue_says_so_instead_of_waiting() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    for _ in 0..=QUEUED_COMMANDS {
        press(&mut panel, KeyCode::Char('c'));
        type_text(&mut panel, "auto");
        press(&mut panel, KeyCode::Enter);
    }
    assert_eq!(
        panel.notice.as_ref().unwrap().0,
        "Something is still being done"
    );
}

#[test]
fn the_key_is_in_the_help() {
    let keys: Vec<String> = with_fan()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "c"));
}
