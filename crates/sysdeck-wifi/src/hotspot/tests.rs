use super::*;

fn form() -> HotspotForm {
    HotspotForm::new("/i".into())
}

fn type_in(form: &mut HotspotForm, text: &str) {
    for c in text.chars() {
        assert_eq!(form.handle_key(KeyCode::Char(c)), Outcome::Open);
    }
}

#[test]
fn it_starts_named_sysdeck_with_wpa2_on_2_4_ghz_and_the_cursor_on_the_password() {
    let form = form();
    assert_eq!(form.name, "sysdeck");
    assert_eq!(
        (form.security, form.band),
        (Security::Wpa2, HotspotBand::Ghz24)
    );
    assert_eq!(form.focus, Field::Password);
}

#[test]
fn the_choices_cycle_with_the_arrows_and_space_and_there_is_no_open_one() {
    let mut form = form();
    form.handle_key(KeyCode::BackTab);
    assert_eq!(form.focus, Field::Security);
    form.handle_key(KeyCode::Right);
    assert_eq!(form.security, Security::Wpa3);
    form.handle_key(KeyCode::Char(' '));
    assert_eq!(form.security, Security::Wpa2, "it goes around: never open");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    assert_eq!(form.focus, Field::Band);
    form.handle_key(KeyCode::Left);
    assert_eq!(form.band, HotspotBand::Ghz5);
}

#[test]
fn the_name_is_bounded_in_bytes_and_clean_and_the_password_is_printable_ascii() {
    let mut form = form();
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    assert_eq!(form.focus, Field::Name);
    type_in(&mut form, &"n".repeat(60));
    assert_eq!(form.name.len(), MAX_SSID);
    form.handle_key(KeyCode::Char('\u{1b}'));
    assert_eq!(form.name.len(), MAX_SSID);
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Char('\u{f1}'));
    assert_eq!(form.typed_len(), 0);
    type_in(&mut form, &"p".repeat(MAX_PASSPHRASE + 4));
    assert_eq!(form.typed_len(), MAX_PASSPHRASE);
}

#[test]
fn enter_with_a_good_password_starts_it_and_forgets_what_was_typed() {
    let mut form = form();
    type_in(&mut form, "hunter2hunter2");
    let Outcome::Submit(Command::StartHotspot {
        interface,
        name,
        security,
        password,
        band,
    }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("expected a hotspot");
    };
    assert_eq!((interface.as_str(), name.as_str()), ("/i", "sysdeck"));
    assert_eq!((security, band), (Security::Wpa2, HotspotBand::Ghz24));
    assert_eq!(password.expose(), "hunter2hunter2");
    assert_eq!(form.typed_len(), 0);
}

#[test]
fn a_short_password_or_no_name_is_refused_and_the_cursor_goes_there() {
    let mut form = form();
    type_in(&mut form, "short");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Refusal::BadPassword), Field::Password)
    );
    form.handle_key(KeyCode::BackTab);
    form.handle_key(KeyCode::BackTab);
    for _ in 0..8 {
        form.handle_key(KeyCode::Backspace);
    }
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Refusal::BadName), Field::Name)
    );
    form.handle_key(KeyCode::Char('x'));
    assert_eq!(form.refusal, None);
}

#[test]
fn escape_gives_up() {
    assert_eq!(form().handle_key(KeyCode::Esc), Outcome::Cancelled);
}
