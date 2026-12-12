use super::*;

fn screen(name: &str) -> Screen {
    Screen {
        name: name.to_owned(),
        position: (0, 0),
        size: (1920, 1080),
    }
}

fn three() -> Choice {
    Choice::new(vec![screen("A"), screen("B"), screen("C")]).unwrap()
}

#[test]
fn with_no_screen_there_is_nothing_to_choose() {
    assert!(Choice::new(Vec::new()).is_none());
}

#[test]
fn nothing_is_chosen_until_enter_and_the_first_is_the_one_waiting() {
    let mut choice = three();
    assert_eq!(choice.selected(), 0);
    assert_eq!(choice.handle(Key::Down), Verdict::Open);
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(1));
}

#[test]
fn up_and_down_stop_at_the_ends() {
    let mut choice = three();
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), 0);
    for _ in 0..5 {
        choice.handle(Key::Down);
    }
    assert_eq!(choice.selected(), 2);
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), 1);
}

#[test]
fn a_number_selects_that_screen_and_one_that_is_not_there_does_nothing() {
    let mut choice = three();
    choice.handle(Key::Number(3));
    assert_eq!(choice.selected(), 2);
    choice.handle(Key::Number(4));
    choice.handle(Key::Number(0));
    assert_eq!(choice.selected(), 2);
    choice.handle(Key::Number(1));
    assert_eq!(choice.selected(), 0);
}

#[test]
fn escape_cancels() {
    assert_eq!(three().handle(Key::Escape), Verdict::Cancelled);
}

#[test]
fn only_nine_screens_are_listed() {
    let many: Vec<Screen> = (0..20).map(|n| screen(&n.to_string())).collect();
    assert_eq!(Choice::new(many).unwrap().screens().len(), MOST_SCREENS);
}
