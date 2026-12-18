use super::*;

const STYLE: Style = Style {
    color: [1, 2, 3],
    width: 4,
};

fn line(from: (i32, i32), to: (i32, i32)) -> Op {
    Op::Line {
        from: Point::new(from.0, from.1),
        to: Point::new(to.0, to.1),
        style: STYLE,
    }
}

fn text(letters: &str) -> Op {
    Op::Text(Text {
        at: Point::new(1, 1),
        text: letters.into(),
        color: [0; 3],
        size: 20,
    })
}

fn document() -> Document {
    Document::new(100, 50).unwrap()
}

#[test]
fn a_picture_has_a_size_that_can_be() {
    assert!(fits(1, 1));
    assert!(fits(LARGEST_SIDE, 1));
    assert!(!fits(0, 5));
    assert!(!fits(5, 0));
    assert!(!fits(LARGEST_SIDE + 1, 1));
    assert!(!fits(1, LARGEST_SIDE + 1));
    assert!(fits(7680, 4320 * 2));
    assert!(!fits(7680, 4320 * 2 + 1));
    assert!(Document::new(0, 3).is_none());
    let d = Document::new(7, 9).unwrap();
    assert_eq!((d.width(), d.height()), (7, 9));
}

#[test]
fn points_are_kept_inside_the_picture() {
    let mut d = document();
    d.add(line((-5, 70), (500, -1))).unwrap();
    assert_eq!(d.operations(), [line((0, 49), (99, 0))]);
}

#[test]
fn a_shape_with_no_size_is_refused() {
    let mut d = document();
    assert_eq!(d.add(line((3, 3), (3, 3))), Err(Refused::Nothing));
    // The same point once clamped.
    assert_eq!(d.add(line((200, 3), (300, 3))), Err(Refused::Nothing));
    let from = Point::new(1, 1);
    for op in [
        Op::Arrow {
            from,
            to: from,
            style: STYLE,
        },
        Op::Rect {
            from,
            to: from,
            style: STYLE,
            filled: true,
        },
        Op::Ellipse {
            from,
            to: from,
            style: STYLE,
            filled: false,
        },
        Op::Pixelate { from, to: from },
        Op::Blur { from, to: from },
    ] {
        assert_eq!(d.add(op), Err(Refused::Nothing));
    }
    assert!(d.operations().is_empty());
}

#[test]
fn the_shapes_with_two_corners_are_all_kept() {
    let mut d = document();
    let (from, to) = (Point::new(1, 2), Point::new(30, 40));
    for op in [
        Op::Arrow {
            from,
            to,
            style: STYLE,
        },
        Op::Rect {
            from,
            to,
            style: STYLE,
            filled: true,
        },
        Op::Ellipse {
            from,
            to,
            style: STYLE,
            filled: false,
        },
        Op::Pixelate { from, to },
        Op::Blur { from, to },
    ] {
        d.add(op.clone()).unwrap();
        assert_eq!(d.operations().last(), Some(&op));
    }
}

#[test]
fn the_width_of_a_line_is_bounded() {
    let mut d = document();
    for (asked, kept) in [(0, WIDTHS.0), (9999, WIDTHS.1), (7, 7)] {
        let op = Op::Line {
            from: Point::new(0, 0),
            to: Point::new(5, 5),
            style: Style {
                width: asked,
                ..STYLE
            },
        };
        d.add(op).unwrap();
        let Some(Op::Line { style, .. }) = d.operations().last() else {
            panic!("not a line");
        };
        assert_eq!(style.width, kept);
    }
}

#[test]
fn a_free_hand_line_has_a_most_of_points_and_at_least_one() {
    let mut d = document();
    let style = STYLE;
    assert_eq!(
        d.add(Op::Free {
            points: vec![],
            style
        }),
        Err(Refused::Nothing)
    );
    let points = vec![Point::new(500, 500); MOST_POINTS + 10];
    d.add(Op::Free { points, style }).unwrap();
    let Some(Op::Free { points, .. }) = d.operations().last() else {
        panic!("not free");
    };
    assert_eq!(points.len(), MOST_POINTS);
    assert!(points.iter().all(|p| *p == Point::new(99, 49)));
    d.add(Op::Free {
        points: vec![Point::new(2, 2)],
        style: Style { width: 99, ..style },
    })
    .unwrap();
    let Some(Op::Free { style, .. }) = d.operations().last() else {
        panic!("not free");
    };
    assert_eq!(style.width, WIDTHS.1);
}

#[test]
fn a_text_is_bounded_and_has_no_control_characters() {
    let mut d = document();
    assert_eq!(d.add(text("")), Err(Refused::Nothing));
    assert_eq!(d.add(text("  \u{7}\n")), Err(Refused::Nothing));
    d.add(text("a\nb\u{1b}[c")).unwrap();
    d.add(text(&"x".repeat(MOST_CHARACTERS + 50))).unwrap();
    let kept: Vec<&str> = d
        .operations()
        .iter()
        .map(|op| match op {
            Op::Text(text) => text.text.as_str(),
            _ => "",
        })
        .collect();
    assert_eq!(kept[0], "ab[c");
    assert_eq!(kept[1].chars().count(), MOST_CHARACTERS);
}

#[test]
fn the_size_and_place_of_a_text_are_bounded() {
    let mut d = document();
    for (asked, kept) in [(1, SIZES.0), (5000, SIZES.1), (30, 30)] {
        d.add(Op::Text(Text {
            at: Point::new(1000, -4),
            text: "hi".into(),
            color: [9, 9, 9],
            size: asked,
        }))
        .unwrap();
        let Some(Op::Text(text)) = d.operations().last() else {
            panic!("not text");
        };
        assert_eq!((text.size, text.at), (kept, Point::new(99, 0)));
        assert_eq!(text.color, [9, 9, 9]);
    }
}

#[test]
fn there_is_a_most_of_operations() {
    let mut d = document();
    for _ in 0..MOST_OPERATIONS {
        d.add(line((0, 0), (9, 9))).unwrap();
    }
    assert_eq!(d.add(line((0, 0), (9, 9))), Err(Refused::Full));
    assert_eq!(d.operations().len(), MOST_OPERATIONS);
    // Undoing leaves room again.
    assert!(d.undo());
    d.add(line((0, 0), (9, 9))).unwrap();
}

#[test]
fn undo_and_redo_walk_the_list() {
    let mut d = document();
    assert!(!d.undo() && !d.redo());
    assert!(!d.can_undo() && !d.can_redo());
    let (a, b) = (line((0, 0), (5, 5)), line((1, 1), (6, 6)));
    d.add(a.clone()).unwrap();
    d.add(b.clone()).unwrap();
    assert!(d.can_undo() && !d.can_redo());
    assert!(d.undo());
    assert_eq!(d.operations(), std::slice::from_ref(&a));
    assert!(d.can_redo());
    assert!(d.redo());
    assert_eq!(d.operations(), [a.clone(), b]);
    assert!(d.undo() && d.undo());
    assert!(d.operations().is_empty());
    assert!(!d.undo());
    // Drawing something new forgets what was undone.
    d.add(a).unwrap();
    assert!(!d.can_redo());
    assert!(!d.redo());
}

#[test]
fn a_refused_operation_does_not_forget_what_was_undone() {
    let mut d = document();
    d.add(line((0, 0), (5, 5))).unwrap();
    d.undo();
    assert_eq!(d.add(text("")), Err(Refused::Nothing));
    assert!(d.can_redo());
}
