use super::*;
use crate::model::{Point, Style};
use crate::testing::{RED, blank, drawn};

const STYLE: Style = Style {
    color: RED,
    width: 1,
};

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

#[test]
fn the_operations_are_drawn_in_order_and_undone_ones_are_not() {
    let mut document = Document::new(5, 5).unwrap();
    document
        .add(Op::Rect {
            from: at(0, 0),
            to: at(4, 4),
            style: STYLE,
            filled: true,
        })
        .unwrap();
    document
        .add(Op::Pixelate {
            from: at(0, 0),
            to: at(4, 4),
        })
        .unwrap();
    let mut pixels = blank(5, 5);
    render(&document, &mut pixels, &mut |_, _| {});
    assert_eq!(drawn(&mut pixels, 5, 5), ["#####"; 5]);
    document.undo();
    document.undo();
    let mut pixels = blank(5, 5);
    render(&document, &mut pixels, &mut |_, _| {});
    assert!(pixels.iter().all(|byte| *byte == 0));
}

#[test]
fn every_kind_of_operation_leaves_its_mark() {
    let mut document = Document::new(40, 40).unwrap();
    let ops = [
        Op::Line {
            from: at(0, 0),
            to: at(0, 5),
            style: STYLE,
        },
        Op::Arrow {
            from: at(5, 0),
            to: at(5, 10),
            style: STYLE,
        },
        Op::Rect {
            from: at(10, 0),
            to: at(15, 5),
            style: STYLE,
            filled: false,
        },
        Op::Ellipse {
            from: at(20, 0),
            to: at(30, 10),
            style: STYLE,
            filled: true,
        },
        Op::Free {
            points: vec![at(35, 0), at(35, 8)],
            style: STYLE,
        },
    ];
    for op in ops {
        document.add(op).unwrap();
    }
    let mut pixels = blank(40, 40);
    render(&document, &mut pixels, &mut |_, _| {});
    let rows = drawn(&mut pixels, 40, 40);
    for x in [0, 5, 10, 25, 35] {
        assert!(rows[1].as_bytes()[x] == b'#', "column {x}");
    }
}

#[test]
fn text_is_left_to_whoever_has_the_fonts() {
    let mut document = Document::new(6, 6).unwrap();
    document
        .add(Op::Text(Text {
            at: at(2, 3),
            text: "hi".into(),
            color: RED,
            size: 20,
        }))
        .unwrap();
    let mut pixels = blank(6, 6);
    let mut seen = Vec::new();
    render(&document, &mut pixels, &mut |text, surface| {
        seen.push((text.text.clone(), text.at, surface.width()));
        surface.fill((0, 0), (0, 0), text.color);
    });
    assert_eq!(seen, [("hi".to_owned(), at(2, 3), 6)]);
    assert_eq!(drawn(&mut pixels, 6, 6)[0], "#.....");
}

#[test]
fn pixels_of_another_size_are_left_alone() {
    let mut document = Document::new(5, 5).unwrap();
    document
        .add(Op::Rect {
            from: at(0, 0),
            to: at(4, 4),
            style: STYLE,
            filled: true,
        })
        .unwrap();
    let mut pixels = vec![0u8; 5 * 5 * 4 - 1];
    render(&document, &mut pixels, &mut |_, _| {});
    assert!(pixels.iter().all(|byte| *byte == 0));
}
