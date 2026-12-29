use super::*;

const SIZE: (u32, u32) = (100, 50);

fn rect(x: u32) -> Rect {
    Rect {
        x,
        y: 0,
        w: 5,
        h: 5,
    }
}

#[test]
fn the_first_two_frames_copy_everything() {
    let mut history = History::default();
    assert_eq!(history.next(&[rect(1)], SIZE), vec![Rect::full(SIZE)]);
    assert_eq!(history.next(&[rect(2)], SIZE), vec![Rect::full(SIZE)]);
}

#[test]
fn then_the_damage_of_this_frame_and_of_the_one_before() {
    let mut history = History::default();
    history.next(&[], SIZE);
    history.next(&[rect(1)], SIZE);
    assert_eq!(history.next(&[rect(2)], SIZE), vec![rect(2), rect(1)]);
    assert_eq!(history.next(&[rect(3)], SIZE), vec![rect(3), rect(2)]);
}

#[test]
fn a_frame_with_no_damage_still_repairs_the_one_before() {
    let mut history = History::default();
    history.next(&[], SIZE);
    history.next(&[], SIZE);
    history.next(&[rect(1)], SIZE);
    assert_eq!(history.next(&[], SIZE), vec![rect(1)]);
    assert_eq!(history.next(&[], SIZE), Vec::<Rect>::new());
}

#[test]
fn too_many_rectangles_become_the_whole_picture() {
    let mut history = History::default();
    history.next(&[], SIZE);
    history.next(&[], SIZE);
    let many: Vec<Rect> = (0..MAX_RECTS as u32 + 1).map(rect).collect();
    assert_eq!(history.next(&many, SIZE), vec![Rect::full(SIZE)]);
}

#[test]
fn rectangles_outside_are_dropped() {
    let mut history = History::default();
    history.next(&[], SIZE);
    history.next(&[], SIZE);
    let outside = Rect {
        x: 500,
        y: 500,
        w: 5,
        h: 5,
    };
    assert_eq!(history.next(&[outside], SIZE), Vec::<Rect>::new());
}

#[test]
fn exactly_the_most_rectangles_are_still_copied_one_by_one() {
    let mut history = History::default();
    history.next(&[], SIZE);
    history.next(&[], SIZE);
    let some: Vec<Rect> = (0..MAX_RECTS as u32).map(rect).collect();
    assert_eq!(history.next(&some, SIZE), some);
}
