use super::*;

const RED: Rgb = [255, 0, 0];
const GREEN: Rgb = [0, 255, 0];

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn editor() -> Editor {
    Editor::new(100, 80, vec![RED, GREEN]).unwrap()
}

fn drag(editor: &mut Editor, from: (i32, i32), to: (i32, i32)) {
    editor.press(at(from.0, from.1));
    editor.motion(at(to.0, to.1));
    editor.release(at(to.0, to.1));
}

fn type_in(editor: &mut Editor, words: &str) {
    for letter in words.chars() {
        editor.key(Key::Char(letter));
    }
}

#[test]
fn it_needs_a_picture_and_colors() {
    assert!(Editor::new(0, 5, vec![RED]).is_none());
    assert!(Editor::new(5, 5, vec![]).is_none());
    let e = editor();
    assert_eq!((e.tool(), e.color_index(), e.width()), (Tool::Arrow, 0, 4));
    assert!(!e.filled() && !e.is_typing());
    assert_eq!(e.palette(), [RED, GREEN]);
    assert!(e.document().operations().is_empty());
}

#[test]
fn dragging_draws_with_the_tool_the_color_and_the_width() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.set_color(1);
    drag(&mut e, (1, 2), (30, 40));
    let style = Style {
        color: GREEN,
        width: 4,
    };
    assert_eq!(
        e.document().operations(),
        [Op::Line {
            from: at(1, 2),
            to: at(30, 40),
            style
        }]
    );
}

#[test]
fn every_tool_makes_its_operation() {
    let mut e = editor();
    e.set_color(0);
    type Wanted = (Tool, fn(&Op) -> bool);
    let wants: [Wanted; 7] = [
        (Tool::Line, |op| matches!(op, Op::Line { .. })),
        (Tool::Arrow, |op| matches!(op, Op::Arrow { .. })),
        (Tool::Rect, |op| {
            matches!(op, Op::Rect { filled: false, .. })
        }),
        (Tool::Ellipse, |op| {
            matches!(op, Op::Ellipse { filled: false, .. })
        }),
        (Tool::Free, |op| matches!(op, Op::Free { .. })),
        (Tool::Pixelate, |op| matches!(op, Op::Pixelate { .. })),
        (Tool::Blur, |op| matches!(op, Op::Blur { .. })),
    ];
    for (tool, is) in wants {
        e.set_tool(tool);
        drag(&mut e, (5, 5), (20, 20));
        assert!(is(e.document().operations().last().unwrap()), "{tool:?}");
    }
    e.set_tool(Tool::Rect);
    e.toggle_fill();
    drag(&mut e, (5, 5), (20, 20));
    assert!(matches!(
        e.document().operations().last(),
        Some(Op::Rect { filled: true, .. })
    ));
    e.set_tool(Tool::Ellipse);
    drag(&mut e, (5, 5), (20, 20));
    assert!(matches!(
        e.document().operations().last(),
        Some(Op::Ellipse { filled: true, .. })
    ));
}

#[test]
fn a_click_draws_nothing_but_a_dot_of_free_hand() {
    let mut e = editor();
    for tool in [Tool::Line, Tool::Arrow, Tool::Rect, Tool::Pixelate] {
        e.set_tool(tool);
        drag(&mut e, (5, 5), (5, 5));
    }
    assert!(e.document().operations().is_empty());
    e.set_tool(Tool::Free);
    drag(&mut e, (5, 5), (5, 5));
    assert_eq!(e.document().operations().len(), 1);
}

#[test]
fn free_hand_follows_the_pointer_to_a_most() {
    let mut e = editor();
    e.set_tool(Tool::Free);
    e.press(at(0, 0));
    assert!(!e.motion(at(0, 0)));
    for step in 1..=(MOST_POINTS as i32 + 50) {
        assert!(e.motion(at(step % 90, 1 + step / 90 % 70)));
    }
    // The stroke itself is bounded, not only what is kept of it.
    assert_eq!(e.stroke.as_ref().map(|s| s.points.len()), Some(MOST_POINTS));
    e.release(at(50, 50));
    let Some(Op::Free { points, .. }) = e.document().operations().last() else {
        panic!("not a stroke");
    };
    assert_eq!(points.len(), MOST_POINTS);
    assert_eq!(points[0], at(0, 0));
}

#[test]
fn the_pointer_is_kept_inside_the_picture() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    drag(&mut e, (-50, -50), (900, 900));
    assert!(matches!(
        e.document().operations(),
        [Op::Line { from, to, .. }] if *from == at(0, 0) && *to == at(99, 79)
    ));
}

#[test]
fn the_motion_with_nothing_pressed_changes_nothing() {
    let mut e = editor();
    assert!(!e.motion(at(4, 4)));
    e.release(at(9, 9));
    assert!(e.document().operations().is_empty());
}

#[test]
fn what_is_dragged_is_shown_before_it_is_let_go() {
    let mut e = editor();
    e.set_tool(Tool::Rect);
    e.press(at(1, 1));
    e.motion(at(10, 10));
    assert!(e.document().operations().is_empty());
    assert_eq!(e.shown().operations().len(), 1);
    e.release(at(10, 10));
    assert_eq!(e.shown().operations().len(), 1);
    assert_eq!(e.document().operations().len(), 1);
}

#[test]
fn text_is_typed_where_it_is_clicked_and_ends_with_enter() {
    let mut e = editor();
    e.set_tool(Tool::Text);
    e.press(at(10, 20));
    assert!(e.is_typing());
    type_in(&mut e, "hola");
    e.key(Key::Char('\u{7}'));
    e.key(Key::Backspace);
    let Some(Op::Text(shown)) = e.shown().operations().last().cloned() else {
        panic!("no text shown");
    };
    assert_eq!(shown.text, "hol|");
    assert!(e.document().operations().is_empty());
    assert_eq!(e.key(Key::Enter), Outcome::Editing);
    assert!(!e.is_typing());
    let Some(Op::Text(text)) = e.document().operations().last().cloned() else {
        panic!("no text kept");
    };
    assert_eq!(
        (text.text.as_str(), text.at, text.color, text.size),
        ("hol", at(10, 20), RED, 30)
    );
}

#[test]
fn while_typing_the_letters_are_not_shortcuts() {
    let mut e = editor();
    e.set_tool(Tool::Text);
    e.press(at(1, 1));
    type_in(&mut e, "lfc[");
    assert_eq!(
        (e.tool(), e.filled(), e.color_index()),
        (Tool::Text, false, 0)
    );
    assert_eq!(e.key(Key::Undo), Outcome::Editing);
    assert_eq!(e.key(Key::Redo), Outcome::Editing);
    assert!(e.is_typing());
}

#[test]
fn escape_while_typing_drops_the_text_and_keeps_the_picture_open() {
    let mut e = editor();
    e.set_tool(Tool::Text);
    e.press(at(1, 1));
    type_in(&mut e, "no");
    assert_eq!(e.key(Key::Escape), Outcome::Editing);
    assert!(!e.is_typing() && e.document().operations().is_empty());
    assert_eq!(e.key(Key::Escape), Outcome::Cancel);
}

#[test]
fn a_text_has_a_most_of_characters_and_an_empty_one_is_nothing() {
    let mut e = editor();
    e.set_tool(Tool::Text);
    e.press(at(1, 1));
    for _ in 0..MOST_CHARACTERS + 20 {
        e.key(Key::Char('x'));
    }
    // What is typed is bounded, not only what is kept of it.
    let typed = e.typing.as_ref().map(|t| t.text.chars().count());
    assert_eq!(typed, Some(MOST_CHARACTERS));
    e.key(Key::Enter);
    let Some(Op::Text(text)) = e.document().operations().last().cloned() else {
        panic!("no text");
    };
    assert_eq!(text.text.chars().count(), MOST_CHARACTERS);
    e.press(at(5, 5));
    e.key(Key::Backspace);
    e.key(Key::Enter);
    assert_eq!(e.document().operations().len(), 1);
    // Backspace over nothing is nothing.
    e.press(at(5, 5));
    e.key(Key::Backspace);
    assert!(e.is_typing());
}

#[test]
fn a_click_elsewhere_or_another_tool_keeps_the_text_typed() {
    let mut e = editor();
    e.set_tool(Tool::Text);
    e.press(at(1, 1));
    type_in(&mut e, "one");
    e.press(at(30, 30));
    assert_eq!(e.document().operations().len(), 1);
    type_in(&mut e, "two");
    e.set_tool(Tool::Line);
    assert_eq!(e.document().operations().len(), 2);
    assert!(!e.is_typing());
    e.set_tool(Tool::Text);
    e.press(at(2, 2));
    type_in(&mut e, "three");
    e.undo();
    assert_eq!(e.document().operations().len(), 2);
    e.set_tool(Tool::Text);
    e.press(at(2, 2));
    type_in(&mut e, "four");
    e.redo();
    assert_eq!(e.document().operations().len(), 3);
}

#[test]
fn enter_keeps_and_escape_cancels() {
    let mut e = editor();
    assert_eq!(e.key(Key::Enter), Outcome::Keep);
    assert_eq!(e.key(Key::Escape), Outcome::Cancel);
    e.set_tool(Tool::Line);
    e.press(at(1, 1));
    // Escape in the middle of a drag only drops the drag.
    assert_eq!(e.key(Key::Escape), Outcome::Editing);
    e.release(at(20, 20));
    assert!(e.document().operations().is_empty());
    assert_eq!(e.key(Key::Backspace), Outcome::Editing);
}

#[test]
fn undo_and_redo_by_key_and_by_call() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    drag(&mut e, (1, 1), (9, 9));
    drag(&mut e, (2, 2), (9, 9));
    assert_eq!(e.key(Key::Undo), Outcome::Editing);
    assert_eq!(e.document().operations().len(), 1);
    e.key(Key::Redo);
    assert_eq!(e.document().operations().len(), 2);
    e.undo();
    e.undo();
    e.undo();
    assert!(e.document().operations().is_empty());
    e.redo();
    assert_eq!(e.document().operations().len(), 1);
}

#[test]
fn another_tool_drops_a_drag_in_progress() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.press(at(1, 1));
    e.set_tool(Tool::Rect);
    e.release(at(9, 9));
    assert!(e.document().operations().is_empty());
}
