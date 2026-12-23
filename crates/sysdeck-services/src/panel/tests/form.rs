use super::*;

fn open_service_form(panel: &mut ServicesPanel) {
    press(panel, KeyCode::Char('n'));
    assert!(panel.captures_text());
}

fn fill(panel: &mut ServicesPanel, text: &str) {
    type_text(panel, text);
    press(panel, KeyCode::Tab);
}

#[test]
fn n_opens_the_form_of_a_service_and_a_good_one_asks_then_is_sent() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-mytool");
    fill(&mut panel, "My tool");
    fill(&mut panel, "/bin/sh -c true");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty(), "it asks first");
    press(&mut panel, KeyCode::Char('y'));
    let sent = sent(&mut panel);
    match &sent[..] {
        [
            Command::Create {
                unit: NewUnit::Service(spec),
                start: true,
            },
        ] => {
            assert_eq!(spec.file_name(), "sysdeck-zz-mytool.service");
            assert_eq!(spec.command, "/bin/sh -c true");
            assert!(spec.description == "My tool");
        }
        other => panic!("{other:?}"),
    }
    assert!(!panel.captures_text());
}

#[test]
fn a_form_with_a_mistake_says_it_in_the_row_and_sends_nothing() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-mytool");
    fill(&mut panel, "d");
    fill(&mut panel, "mytool --serve");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    assert!(sent(&mut panel).is_empty());
    assert!(panel.captures_text(), "the form stays open to be fixed");
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
}

#[test]
fn a_timer_for_the_service_of_its_name_is_made_with_the_time_typed() {
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "backup");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    for _ in 0.."daily".len() {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "Mon *-*-* 08:00");
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    match &sent(&mut panel)[..] {
        [
            Command::Create {
                unit: NewUnit::Timer(spec),
                start: true,
            },
        ] => {
            assert_eq!(spec.file_name(), "backup.timer");
            assert_eq!(spec.service(), "backup.service");
            assert_eq!(spec.when, When::Calendar("Mon *-*-* 08:00".into()));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_answer_of_a_made_unit_says_where_it_is() {
    let mut panel = panel();
    panel.apply(Box::new(Message::Done(Ok(Some(
        "/h/.config/systemd/user/a.service".into(),
    )))));
    assert!(
        panel
            .notice
            .as_ref()
            .is_some_and(|(m, ok)| *ok && m.contains("a.service"))
    );
}

fn send_form(panel: &mut ServicesPanel) -> bool {
    press(panel, KeyCode::Enter);
    press(panel, KeyCode::Char('y'));
    !sent(panel).is_empty()
}

#[test]
fn a_program_that_is_not_there_or_a_bad_time_or_a_missing_service_is_refused_in_the_form() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "sysdeck-zz-nothing");
    fill(&mut panel, "d");
    fill(&mut panel, "/no/such/program");
    assert!(!send_form(&mut panel), "the program does not exist");
    assert!(panel.captures_text());
    press(&mut panel, KeyCode::Esc);
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "backup");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    for _ in 0.."daily".len() {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "blabla");
    assert!(!send_form(&mut panel), "that is not a calendar time");
    press(&mut panel, KeyCode::Esc);
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('N'));
    fill(&mut panel, "sysdeck-zz-lonely");
    assert!(
        !send_form(&mut panel),
        "there is no service of that name to start"
    );
}

#[test]
fn a_name_the_manager_already_lists_is_refused_in_the_form() {
    let mut panel = with_both_scopes();
    open_service_form(&mut panel);
    fill(&mut panel, "backup");
    fill(&mut panel, "d");
    fill(&mut panel, "/bin/sh -c true");
    assert!(!send_form(&mut panel), "backup.service is listed");
}
