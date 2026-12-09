use super::*;

#[test]
fn a_low_battery_says_how_far_down_it_is_and_what_comes_next() {
    let (summary, body) = low_battery(15, Action::Hibernate);

    assert!(summary.contains("15"), "{summary}");
    assert!(body.contains("hibernate"), "{body}");
}

#[test]
fn a_failure_says_what_could_not_be_done_and_why_without_control_characters() {
    let (summary, body) = action_failed(Action::Suspend, "no\x1b[31m way\n");

    assert!(summary.contains("suspend"), "{summary}");
    assert_eq!(body, "no[31m way");
}

#[test]
fn doing_nothing_has_nothing_to_say() {
    assert_eq!(
        low_battery(15, Action::Nothing),
        (String::new(), String::new())
    );
    assert_eq!(
        action_failed(Action::Nothing, "x"),
        (String::new(), String::new())
    );
}

#[test]
fn the_catalogs_have_the_same_keys() {
    sysdeck_testutil::assert_same_keys(
        include_str!("../../locales/en-US.yml"),
        include_str!("../../locales/es-ES.yml"),
    );
}
