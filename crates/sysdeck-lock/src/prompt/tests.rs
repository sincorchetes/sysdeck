use super::*;

fn typed(keys: &[Key<'_>]) -> Prompt {
    let mut prompt = Prompt::default();
    for &key in keys {
        assert!(prompt.press(key).is_none());
    }
    prompt
}

fn submitted(prompt: &mut Prompt) -> Vec<u8> {
    prompt.press(Key::Enter).unwrap().as_bytes().to_vec()
}

#[test]
fn enter_gives_what_was_typed_and_keeps_none_of_it() {
    let mut prompt = typed(&[Key::Text("a"), Key::Text("ñ"), Key::Text("c")]);
    assert_eq!(prompt.length(), 3);
    assert_eq!(submitted(&mut prompt), "añc".as_bytes());
    assert_eq!((prompt.length(), prompt.status()), (0, Status::Checking));
}

#[test]
fn enter_with_nothing_typed_checks_nothing() {
    let prompt = typed(&[Key::Enter]);
    assert_eq!(prompt.status(), Status::Asking);
}

#[test]
fn erasing_takes_a_whole_character() {
    let mut prompt = typed(&[Key::Text("a"), Key::Text("€"), Key::Erase]);
    assert_eq!(submitted(&mut prompt), b"a");
    let mut prompt = typed(&[Key::Erase, Key::Text("b"), Key::Erase, Key::Erase]);
    assert!(prompt.press(Key::Enter).is_none());
}

#[test]
fn clearing_takes_everything() {
    let prompt = typed(&[Key::Text("abc"), Key::Clear]);
    assert_eq!(prompt.length(), 0);
}

#[test]
fn control_characters_are_not_part_of_a_password() {
    let prompt = typed(&[Key::Text("\u{15}"), Key::Text("\r"), Key::Text("x")]);
    assert_eq!(prompt.length(), 1);
}

#[test]
fn a_refusal_is_said_until_something_else_is_typed() {
    let mut prompt = typed(&[Key::Text("a")]);
    let _ = prompt.press(Key::Enter);
    prompt.refused();
    assert_eq!(prompt.status(), Status::Wrong);
    let _ = prompt.press(Key::Text("b"));
    assert_eq!(prompt.status(), Status::Asking);
}

#[test]
fn what_is_past_the_longest_password_is_not_taken() {
    let mut prompt = Prompt::default();
    for _ in 0..2000 {
        let _ = prompt.press(Key::Text("a"));
    }
    assert!(prompt.length() <= 512);
}
