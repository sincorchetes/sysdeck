use super::*;

fn open_curve(panel: &mut SensorsPanel) {
    press(panel, KeyCode::Char('j'));
    press(panel, KeyCode::Char('u'));
}

#[test]
fn u_on_a_fan_opens_the_box_and_the_name_of_a_curve_is_sent() {
    let mut panel = with_fan();
    open_curve(&mut panel);
    assert!(panel.captures_text());
    type_text(&mut panel, "Quiet");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Curve {
            fan: "nct6775:place:1".into(),
            preset: "quiet".into()
        }]
    );
}

#[test]
fn auto_in_the_box_of_the_curve_gives_the_fan_back_and_a_name_that_is_not_ours_is_told() {
    let mut panel = with_fan();
    open_curve(&mut panel);
    type_text(&mut panel, "auto");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Release {
            fan: "nct6775:place:1".into()
        }]
    );
    press(&mut panel, KeyCode::Char('u'));
    type_text(&mut panel, "turbo");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    let notice = panel.notice.clone().unwrap().0;
    assert!(
        notice.contains("quiet") && notice.contains("balanced") && notice.contains("performance"),
        "{notice}"
    );
}

#[test]
fn u_on_something_that_is_no_fan_to_control_says_so_and_escape_gives_up_the_box() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('u'));
    assert!(!panel.captures_text() && panel.notice.as_ref().unwrap().0.contains("not a fan"));
    open_curve(&mut panel);
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text() && sent(&mut panel).is_empty());
}

#[test]
fn what_the_job_says_about_the_curves_is_what_the_panel_knows_of_them() {
    let mut panel = with_fan();
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(panel.curve_of_fan(), None);
    panel.apply(Box::new(Message::Following(vec![(
        "nct6775:place:1".into(),
        "quiet".into(),
    )])));
    assert_eq!(panel.curve_of_fan(), Some("quiet"));
    panel.apply(Box::new(Message::Following(vec![])));
    assert_eq!(panel.curve_of_fan(), None);
}

#[test]
fn the_key_of_the_curve_is_in_the_help() {
    let keys: Vec<String> = with_fan()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    assert!(keys.iter().any(|k| k == "u"));
}
