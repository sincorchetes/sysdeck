use super::*;

fn screen(name: &str) -> Item {
    Item::Screen(Screen {
        name: name.to_owned(),
        position: (0, 0),
        size: (1920, 1080),
    })
}

fn window(title: &str) -> Item {
    Item::Window(Window {
        identifier: title.to_lowercase(),
        title: title.to_owned(),
        app_id: "foot".to_owned(),
    })
}

fn three() -> Choice {
    Choice::new(vec![screen("A"), screen("B"), window("C")]).unwrap()
}

#[test]
fn with_nothing_there_is_nothing_to_choose() {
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
fn up_and_down_stop_at_the_ends_and_cross_from_screens_to_windows() {
    let mut choice = three();
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), 0);
    for _ in 0..5 {
        choice.handle(Key::Down);
    }
    assert_eq!(choice.selected(), 2);
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(2));
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), 1);
}

#[test]
fn a_number_selects_that_item_and_one_that_is_not_there_does_nothing() {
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
fn only_so_many_are_listed_and_the_arrows_reach_those_beyond_the_ninth() {
    let many: Vec<Item> = (0..40).map(|n| window(&n.to_string())).collect();
    let mut choice = Choice::new(many).unwrap();
    assert_eq!(choice.items().len(), MOST_ITEMS);
    for _ in 0..MOST_ITEMS {
        choice.handle(Key::Down);
    }
    assert_eq!(choice.selected(), MOST_ITEMS - 1);
    // The number keys reach the first nine.
    choice.handle(Key::Number(9));
    assert_eq!(choice.selected(), 8);
}
