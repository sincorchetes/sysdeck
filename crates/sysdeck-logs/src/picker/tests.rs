use super::*;

fn picker() -> UnitPicker {
    let mut picker = UnitPicker::new(None);
    picker.fill(vec![
        "cron.service".into(),
        "nginx.service".into(),
        "sshd.service".into(),
    ]);
    picker
}

fn type_text(picker: &mut UnitPicker, text: &str) {
    for c in text.chars() {
        picker.handle_key(KeyCode::Char(c));
    }
}

#[test]
fn it_lists_any_then_every_unit_and_the_cursor_starts_on_the_unit_shown() {
    assert_eq!(picker().rows().len(), 4);
    assert_eq!(picker().rows()[0], None);
    let mut shown = UnitPicker::new(Some("nginx.service".into()));
    shown.fill(vec!["cron.service".into(), "nginx.service".into()]);
    assert_eq!(shown.at, 2);
}

#[test]
fn typing_narrows_the_list_whatever_the_case_and_enter_picks_the_row() {
    let mut picker = picker();
    type_text(&mut picker, "SS");
    assert_eq!(picker.rows(), vec![Some("sshd.service".to_owned())]);
    assert_eq!(
        picker.handle_key(KeyCode::Enter),
        Picked::Chosen(Some("sshd.service".into()))
    );
}

#[test]
fn a_name_the_journal_does_not_list_is_offered_as_typed_and_other_characters_are_dropped() {
    let mut picker = picker();
    type_text(&mut picker, "zz;x y");
    assert_eq!(picker.typed, "zzxy");
    assert_eq!(
        picker.handle_key(KeyCode::Enter),
        Picked::Chosen(Some("zzxy".into()))
    );
}

#[test]
fn while_the_journal_has_not_answered_any_can_be_picked_and_esc_cancels() {
    let mut picker = UnitPicker::new(None);
    assert_eq!(picker.handle_key(KeyCode::Enter), Picked::Chosen(None));
    assert_eq!(picker.handle_key(KeyCode::Esc), Picked::Cancelled);
}

#[test]
fn the_cursor_stops_at_both_ends() {
    let mut picker = picker();
    picker.handle_key(KeyCode::Up);
    assert_eq!(picker.at, 0);
    picker.handle_key(KeyCode::End);
    picker.handle_key(KeyCode::Down);
    assert_eq!(picker.at, 3);
}

#[test]
fn tab_shows_one_kind_of_unit_at_a_time() {
    let mut picker = UnitPicker::new(None);
    picker.fill(vec![
        "a.service".into(),
        "b.timer".into(),
        "c.target".into(),
    ]);
    picker.handle_key(KeyCode::Tab);
    assert_eq!(picker.rows(), vec![Some("a.service".to_owned())]);
    picker.handle_key(KeyCode::Tab);
    assert_eq!(picker.rows(), vec![Some("b.timer".to_owned())]);
    picker.handle_key(KeyCode::BackTab);
    picker.handle_key(KeyCode::BackTab);
    assert_eq!(picker.rows().len(), 4, "any, and every unit");
}
