use super::*;
use crate::fixtures::loaded;

fn picker(op: Op, mime: &str) -> Picker {
    let loaded = loaded();
    Picker::new(op, mime, &loaded.catalog, &loaded.config)
}

fn ids(picker: &Picker) -> Vec<&str> {
    picker.choices.iter().map(|c| c.id.as_str()).collect()
}

#[test]
fn the_default_and_the_removal_choose_among_the_apps_that_open_the_type() {
    let set = picker(Op::SetDefault, "text/html");
    assert_eq!(ids(&set), ["browser.desktop", "editor.desktop"]);
    assert_eq!(set.choices[0].name, "Browser");
    assert_eq!(
        (set.op, set.mime.as_str(), set.cursor),
        (Op::SetDefault, "text/html", 0)
    );
    assert_eq!(ids(&picker(Op::Remove, "text/plain")), ["editor.desktop"]);
}

#[test]
fn adding_offers_every_app_that_says_it_opens_the_type() {
    let loaded = loaded();
    let mut config = loaded.config.user().clone();
    config = sysdeck_mimeapps::remove_association(&config, "text/html", "browser.desktop").unwrap();
    let config = Config::new(config, vec![]);
    let remove = Picker::new(Op::Remove, "text/html", &loaded.catalog, &config);
    assert_eq!(ids(&remove), ["editor.desktop"]);
    let add = Picker::new(Op::Add, "text/html", &loaded.catalog, &config);
    assert_eq!(ids(&add), ["browser.desktop", "editor.desktop"]);
}

#[test]
fn a_type_nothing_opens_has_no_choice() {
    assert!(picker(Op::SetDefault, "audio/mpeg").choices.is_empty());
    assert!(picker(Op::Add, "audio/mpeg").choices.is_empty());
}

#[test]
fn an_app_that_is_not_installed_is_not_offered() {
    let loaded = loaded();
    let user =
        sysdeck_mimeapps::add_association(loaded.config.user(), "audio/mpeg", "gone.desktop")
            .unwrap();
    let config = Config::new(user, vec![]);
    let picker = Picker::new(Op::Remove, "audio/mpeg", &loaded.catalog, &config);
    assert!(
        picker.choices.is_empty(),
        "an app that is not installed is not offered"
    );
}

#[test]
fn the_cursor_moves_and_stops_at_both_ends() {
    let mut picker = picker(Op::SetDefault, "text/html");
    assert_eq!(picker.press(KeyCode::Up), Pressed::Nothing);
    assert_eq!(picker.cursor, 0);
    picker.press(KeyCode::Down);
    assert_eq!(picker.cursor, 1);
    picker.press(KeyCode::Char('j'));
    assert_eq!(picker.cursor, 1);
    picker.press(KeyCode::Char('k'));
    assert_eq!(picker.cursor, 0);
}

#[test]
fn enter_chooses_the_one_under_the_cursor_and_escape_closes() {
    let mut picker = picker(Op::SetDefault, "text/html");
    picker.press(KeyCode::Down);
    let chosen = picker.press(KeyCode::Enter);
    assert_eq!(
        chosen,
        Pressed::Chosen(Choice {
            id: "editor.desktop".into(),
            name: "Editor".into()
        })
    );
    assert_eq!(picker.press(KeyCode::Esc), Pressed::Close);
    assert_eq!(picker.press(KeyCode::Char('z')), Pressed::Nothing);
}

#[test]
fn enter_on_an_empty_picker_chooses_nothing() {
    let mut picker = picker(Op::SetDefault, "audio/mpeg");
    assert_eq!(picker.press(KeyCode::Enter), Pressed::Nothing);
    assert_eq!(picker.press(KeyCode::Down), Pressed::Nothing);
    assert_eq!(picker.cursor, 0);
}
