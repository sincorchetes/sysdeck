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
fn nothing_waits_at_first_and_enter_shares_nothing_until_the_user_points_at_one() {
    let mut choice = three();
    assert_eq!(choice.selected(), None);
    // An Enter that was on its way to another window when the box took the keyboard.
    assert_eq!(choice.handle(Key::Enter), Verdict::Open);
    assert_eq!(choice.handle(Key::Enter), Verdict::Open);
    assert_eq!(choice.selected(), None);
    assert_eq!(choice.handle(Key::Down), Verdict::Open);
    assert_eq!(choice.selected(), Some(0));
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![0]));
}

#[test]
fn the_first_arrow_points_at_the_first_one_whichever_it_is() {
    let mut choice = three();
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), Some(0));
    choice.handle(Key::Down);
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![1]));
}

#[test]
fn up_and_down_stop_at_the_ends_and_cross_from_screens_to_windows() {
    let mut choice = three();
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), Some(0));
    for _ in 0..5 {
        choice.handle(Key::Down);
    }
    assert_eq!(choice.selected(), Some(2));
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![2]));
    choice.handle(Key::Up);
    assert_eq!(choice.selected(), Some(1));
}

#[test]
fn a_number_selects_that_item_and_one_that_is_not_there_does_nothing() {
    let mut choice = three();
    choice.handle(Key::Number(3));
    assert_eq!(choice.selected(), Some(2));
    choice.handle(Key::Number(4));
    choice.handle(Key::Number(0));
    assert_eq!(choice.selected(), Some(2));
    choice.handle(Key::Number(1));
    assert_eq!(choice.selected(), Some(0));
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
    assert_eq!(choice.selected(), Some(MOST_ITEMS - 1));
    // The number keys reach the first nine.
    choice.handle(Key::Number(9));
    assert_eq!(choice.selected(), Some(8));
}

fn several() -> Choice {
    three().several(true)
}

#[test]
fn with_one_to_choose_space_does_nothing_and_enter_shares_the_one_waiting() {
    let mut choice = three();
    choice.handle(Key::Space);
    assert_eq!(choice.handle(Key::Enter), Verdict::Open, "nothing waits");
    choice.handle(Key::Number(1));
    choice.handle(Key::Space);
    assert!(!choice.is_marked(0));
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![0]));
}

#[test]
fn with_several_space_marks_and_unmarks_and_enter_shares_what_is_marked_in_order() {
    let mut choice = several();
    choice.handle(Key::Number(3));
    choice.handle(Key::Space);
    choice.handle(Key::Number(1));
    choice.handle(Key::Space);
    assert!(choice.is_marked(0) && choice.is_marked(2) && !choice.is_marked(1));
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![0, 2]));
    choice.handle(Key::Space);
    assert!(!choice.is_marked(0));
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![2]));
}

#[test]
fn with_several_and_nothing_marked_enter_shares_the_one_waiting() {
    let mut choice = several();
    choice.handle(Key::Space);
    assert!(!choice.is_marked(0), "nothing waits to be marked");
    assert_eq!(choice.handle(Key::Enter), Verdict::Open);
    choice.handle(Key::Down);
    choice.handle(Key::Down);
    assert_eq!(choice.handle(Key::Enter), Verdict::Chosen(vec![1]));
}

#[test]
fn no_more_than_so_many_are_marked() {
    let many: Vec<Item> = (0..MOST_ITEMS).map(|n| window(&n.to_string())).collect();
    let mut choice = Choice::new(many).unwrap().several(true);
    for _ in 0..MOST_ITEMS {
        choice.handle(Key::Space);
        choice.handle(Key::Down);
    }
    let Verdict::Chosen(chosen) = choice.handle(Key::Enter) else {
        panic!("Enter chooses");
    };
    assert_eq!(chosen, (0..MOST_MARKED).collect::<Vec<_>>());
}

#[test]
fn a_click_makes_a_line_wait_and_a_second_one_on_it_shares_it() {
    let mut choice = three();
    assert_eq!(choice.click(2), Verdict::Open);
    assert_eq!(choice.selected(), Some(2));
    assert_eq!(choice.click(2), Verdict::Chosen(vec![2]));
}

#[test]
fn a_click_beyond_the_list_does_nothing() {
    let mut choice = three();
    assert_eq!(choice.click(3), Verdict::Open);
    assert_eq!(choice.selected(), None);
}

#[test]
fn with_several_a_click_marks_and_unmarks_and_never_shares() {
    let mut choice = three().several(true);
    assert_eq!(choice.click(1), Verdict::Open);
    assert!(choice.is_marked(1));
    assert_eq!(choice.click(1), Verdict::Open);
    assert!(!choice.is_marked(1));
}
