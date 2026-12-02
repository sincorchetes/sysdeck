use super::*;

fn defaults() -> WifiSettings {
    WifiSettings {
        autoconnect: true,
        priority: 0,
        metered: Metered::Unknown,
        mac: MacMode::Default,
        bssid: String::new(),
        band: Band::Any,
        power_save: PowerSave::Default,
    }
}

fn form() -> SettingsForm {
    SettingsForm::new("cafe".into(), &defaults())
}

fn press(form: &mut SettingsForm, keys: &[KeyCode]) {
    for key in keys {
        assert_eq!(form.handle_key(*key), Outcome::Open, "{key:?}");
    }
}

fn type_in(form: &mut SettingsForm, text: &str) {
    for c in text.chars() {
        press(form, &[KeyCode::Char(c)]);
    }
}

fn go_to(form: &mut SettingsForm, field: Field) {
    for _ in 0..FIELDS.len() {
        if form.focus == field {
            return;
        }
        press(form, &[KeyCode::Tab]);
    }
}

#[test]
fn the_form_starts_with_what_the_profile_has() {
    let form = SettingsForm::new(
        "x".into(),
        &WifiSettings {
            autoconnect: false,
            priority: -5,
            ..defaults()
        },
    );
    assert!(!form.autoconnect);
    assert_eq!(form.priority, "-5");
}

#[test]
fn space_and_the_arrows_flip_and_cycle_the_choices() {
    let mut form = form();
    press(&mut form, &[KeyCode::Char(' ')]);
    assert!(!form.autoconnect);
    go_to(&mut form, Field::Metered);
    press(&mut form, &[KeyCode::Right]);
    assert_eq!(form.metered, Metered::Yes);
    press(&mut form, &[KeyCode::Left, KeyCode::Left]);
    assert_eq!(form.metered, Metered::No, "it goes around");
    go_to(&mut form, Field::Band);
    press(&mut form, &[KeyCode::Right]);
    assert_eq!(form.band, Band::A);
    go_to(&mut form, Field::PowerSave);
    press(&mut form, &[KeyCode::Right, KeyCode::Right]);
    assert_eq!(form.power_save, PowerSave::Disable);
    go_to(&mut form, Field::Mac);
    press(&mut form, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);
    assert_eq!(form.mac, MacMode::Random);
}

#[test]
fn a_hand_set_hardware_address_stays_among_the_choices() {
    let fixed = MacMode::Fixed("00:11:22:33:44:55".into());
    let mut form = SettingsForm::new(
        "x".into(),
        &WifiSettings {
            mac: fixed.clone(),
            ..defaults()
        },
    );
    go_to(&mut form, Field::Mac);
    press(&mut form, &[KeyCode::Right]);
    assert_eq!(
        form.mac,
        MacMode::Default,
        "it goes around past the hand-set one"
    );
    press(&mut form, &[KeyCode::Left]);
    assert_eq!(form.mac, fixed);
}

#[test]
fn the_priority_takes_digits_and_a_minus_and_the_address_hex_and_colons() {
    let mut form = form();
    go_to(&mut form, Field::Priority);
    press(&mut form, &[KeyCode::Backspace]);
    type_in(&mut form, "-1a2");
    assert_eq!(form.priority, "-12");
    go_to(&mut form, Field::Bssid);
    type_in(&mut form, "aa:bq:ZZ");
    assert_eq!(form.bssid, "aa:b:");
    type_in(&mut form, &"f".repeat(40));
    assert_eq!(form.bssid.len(), MAX_TYPED);
}

#[test]
fn typing_in_a_choice_row_changes_nothing() {
    let mut form = form();
    type_in(&mut form, "xyz-1");
    assert_eq!(form.priority, "0");
}

#[test]
fn enter_asks_and_only_a_yes_saves_what_was_typed() {
    let mut form = form();
    go_to(&mut form, Field::Priority);
    type_in(&mut form, "5");
    press(&mut form, &[KeyCode::Enter]);
    assert!(form.confirming);
    press(&mut form, &[KeyCode::Char('n')]);
    assert!(!form.confirming);
    press(&mut form, &[KeyCode::Enter]);
    let outcome = form.handle_key(KeyCode::Char('y'));
    assert_eq!(
        outcome,
        Outcome::Apply(WifiSettings {
            priority: 5,
            ..defaults()
        })
    );
}

#[test]
fn settings_that_cannot_be_saved_say_why_and_move_the_cursor() {
    let mut form = form();
    go_to(&mut form, Field::Priority);
    type_in(&mut form, "9999");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Invalid::Priority), Field::Priority)
    );
    press(&mut form, &[KeyCode::Backspace]);
    assert_eq!(form.refusal, None);
    for _ in 0..4 {
        press(&mut form, &[KeyCode::Backspace]);
    }
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(form.refusal, Some(Invalid::Priority), "no number at all");
    type_in(&mut form, "1");
    go_to(&mut form, Field::Bssid);
    type_in(&mut form, "aa:bb");
    press(&mut form, &[KeyCode::Enter]);
    assert_eq!(
        (form.refusal, form.focus),
        (Some(Invalid::Bssid), Field::Bssid)
    );
}

#[test]
fn escape_gives_up_but_not_while_a_question_waits() {
    assert_eq!(form().handle_key(KeyCode::Esc), Outcome::Cancelled);
    let mut asking = form();
    press(&mut asking, &[KeyCode::Enter]);
    press(&mut asking, &[KeyCode::Esc]);
    assert!(!asking.confirming, "any other key goes back");
}
