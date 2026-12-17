use super::*;

fn type_in(form: &mut Form, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

fn target() -> Target {
    Target {
        name: "k".into(),
        fingerprint: "SHA256:abc".into(),
    }
}

fn new_key(taken: &[&str]) -> Form {
    Form::generate(taken.iter().map(|s| (*s).to_owned()).collect(), "ana@host")
}

fn clear(form: &mut Form) {
    for _ in 0..80 {
        form.handle_key(KeyCode::Backspace);
    }
}

fn next(form: &mut Form) {
    form.handle_key(KeyCode::Tab);
}

#[test]
fn a_new_key_starts_with_a_name_and_a_comment_and_is_made_as_asked() {
    let mut form = new_key(&[]);
    let Outcome::Send(Command::Generate(spec)) = form.handle_key(KeyCode::Enter) else {
        panic!("it can be made as it is");
    };
    assert_eq!(spec.name, "id_ed25519");
    assert_eq!(spec.kind, Kind::Ed25519);
    assert_eq!(spec.comment, "ana@host");
    assert!(spec.passphrase.is_empty());
}

#[test]
fn the_type_and_the_passphrase_are_taken() {
    let mut form = new_key(&[]);
    clear(&mut form);
    type_in(&mut form, "work.key");
    next(&mut form);
    form.handle_key(KeyCode::Right);
    next(&mut form);
    next(&mut form);
    type_in(&mut form, "secret");
    next(&mut form);
    type_in(&mut form, "secret");
    let Outcome::Send(Command::Generate(spec)) = form.handle_key(KeyCode::Enter) else {
        panic!("it is complete");
    };
    assert_eq!((spec.name.as_str(), spec.kind), ("work.key", Kind::Rsa4096));
    assert_eq!(spec.passphrase.as_str(), "secret");
}

#[test]
fn a_name_that_is_not_one_or_is_taken_is_refused_on_its_row() {
    let mut form = new_key(&["id_ed25519"]);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "taken");
    clear(&mut form);
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "empty");
    type_in(&mut form, ".hidden");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, "a dot");
    clear(&mut form);
    type_in(&mut form, "a.pub");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open, ".pub");
    clear(&mut form);
    type_in(&mut form, "a/b ?");
    assert_eq!(
        form.form().typed(0),
        "ab",
        "only the characters of a name are typed"
    );
}

#[test]
fn two_passphrases_that_differ_are_refused() {
    let mut form = new_key(&[]);
    for _ in 0..3 {
        next(&mut form);
    }
    type_in(&mut form, "one");
    next(&mut form);
    type_in(&mut form, "two");
    assert_eq!(form.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(form.form().focus_row(), 4);
}

#[test]
fn escape_leaves_every_form() {
    for mut form in [
        new_key(&[]),
        Form::comment(target(), "x"),
        Form::passphrase(target(), true),
        Form::unlock(target()),
    ] {
        assert_eq!(form.handle_key(KeyCode::Esc), Outcome::Cancelled);
    }
}

#[test]
fn a_comment_starts_with_the_one_there_is_and_is_trimmed() {
    let mut form = Form::comment(target(), "old");
    assert_eq!(form.form().typed(0), "old");
    clear(&mut form);
    type_in(&mut form, "  new one ");
    assert_eq!(
        form.handle_key(KeyCode::Enter),
        Outcome::Send(Command::SetComment {
            name: "k".into(),
            fingerprint: "SHA256:abc".into(),
            comment: "new one".into(),
        })
    );
}

#[test]
fn a_locked_key_asks_for_the_current_passphrase_and_an_open_one_does_not() {
    let mut locked = Form::passphrase(target(), true);
    type_in(&mut locked, "old");
    next(&mut locked);
    type_in(&mut locked, "new");
    next(&mut locked);
    type_in(&mut locked, "new");
    let Outcome::Send(Command::ChangePassphrase { old, new, .. }) =
        locked.handle_key(KeyCode::Enter)
    else {
        panic!("it is complete");
    };
    assert_eq!((old.as_str(), new.as_str()), ("old", "new"));

    let mut open = Form::passphrase(target(), false);
    type_in(&mut open, "fresh");
    next(&mut open);
    type_in(&mut open, "fresh");
    let Outcome::Send(Command::ChangePassphrase { old, new, .. }) = open.handle_key(KeyCode::Enter)
    else {
        panic!("it is complete");
    };
    assert_eq!((old.as_str(), new.as_str()), ("", "fresh"));
}

#[test]
fn an_empty_new_passphrase_takes_it_off() {
    let mut form = Form::passphrase(target(), true);
    type_in(&mut form, "old");
    let Outcome::Send(Command::ChangePassphrase { new, .. }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("empty and empty are the same");
    };
    assert!(new.is_empty());
}

#[test]
fn a_passphrase_that_does_not_repeat_is_refused_in_both_cases() {
    let mut locked = Form::passphrase(target(), true);
    next(&mut locked);
    type_in(&mut locked, "a");
    assert_eq!(locked.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(locked.form().focus_row(), 2);
    let mut open = Form::passphrase(target(), false);
    type_in(&mut open, "a");
    assert_eq!(open.handle_key(KeyCode::Enter), Outcome::Open);
    assert_eq!(open.form().focus_row(), 1);
}

#[test]
fn the_passphrase_of_a_key_going_to_the_agent_is_sent_as_it_is() {
    let mut form = Form::unlock(target());
    type_in(&mut form, "open sesame");
    let Outcome::Send(Command::AddToAgent {
        passphrase, name, ..
    }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("it is one row");
    };
    assert_eq!((passphrase.as_str(), name.as_str()), ("open sesame", "k"));
}

#[test]
fn a_comment_takes_any_printable_character_and_no_control_one() {
    let mut form = Form::comment(target(), "");
    type_in(&mut form, "a\u{7}b \u{e9}\u{4e2d}");
    assert_eq!(form.form().typed(0), "ab \u{e9}\u{4e2d}");
    let mut new = new_key(&[]);
    next(&mut new);
    next(&mut new);
    type_in(&mut new, "\u{7}!");
    assert_eq!(new.form().typed(2), "ana@host!");
}

#[test]
fn a_form_is_drawn() {
    use ratatui::{Terminal, backend::TestBackend};
    let form = Form::passphrase(target(), true);
    let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..20)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(text.contains("Passphrase of k") && text.contains("Current passphrase"));
}

fn drawn(form: &Form) -> String {
    use ratatui::{Terminal, backend::TestBackend};
    let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..24)
        .flat_map(|y| (0..120).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect()
}

#[test]
fn a_new_key_says_how_strong_its_passphrase_is_as_it_is_typed() {
    let mut form = Form::generate(vec![], "me@host");
    assert!(drawn(&form).contains("Strength"));
    for _ in 0..3 {
        form.handle_key(KeyCode::Tab);
    }
    type_in(&mut form, "password");
    assert!(drawn(&form).contains("weak"), "{}", drawn(&form));
    for _ in 0..8 {
        form.handle_key(KeyCode::Backspace);
    }
    type_in(&mut form, "k9#Vq2!xLp7@mZ4w");
    assert!(drawn(&form).contains("strong"), "{}", drawn(&form));
    assert!(
        !drawn(&form).contains("k9#Vq2"),
        "the passphrase stays hidden"
    );
}

#[test]
fn what_the_key_is_known_by_does_not_make_a_passphrase() {
    let mut form = Form::generate(vec![], "me@host");
    for _ in 0..3 {
        form.handle_key(KeyCode::Tab);
    }
    type_in(&mut form, "Rex-Vault-me@host-9x!Q");
    assert!(drawn(&form).contains("moderate"), "{}", drawn(&form));
}

#[test]
fn a_key_with_no_passphrase_is_said_to_have_none_and_is_still_made() {
    let mut form = Form::generate(vec![], "");
    assert!(drawn(&form).contains("none"));
    assert!(matches!(form.handle_key(KeyCode::Enter), Outcome::Send(_)));
}

#[test]
fn a_new_passphrase_for_a_key_shows_its_strength_too() {
    let target = Target {
        name: "id_work".into(),
        fingerprint: "SHA256:x".into(),
    };
    let mut form = Form::passphrase(target, true);
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "id_work-2026");
    assert!(drawn(&form).contains("Strength"));
    assert!(!drawn(&form).contains("strong"), "{}", drawn(&form));
}
