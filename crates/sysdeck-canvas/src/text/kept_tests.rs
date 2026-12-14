use std::sync::Arc;

use super::*;
use crate::Canvas;

fn same(a: &Line, b: &Line) -> bool {
    Arc::ptr_eq(&a.0, &b.0)
}

#[test]
fn the_same_text_is_shaped_once() {
    let mut writer = Writer::new();
    let first = writer.line("workspace", 14.0);
    assert!(same(&first, &writer.line("workspace", 14.0)));
    let wrapped = writer.paragraph("a song", 14.0, 100.0, 1, false);
    assert!(same(
        &wrapped,
        &writer.paragraph("a song", 14.0, 100.0, 1, false)
    ));
}

#[test]
fn another_size_width_weight_or_lines_is_another_shape() {
    let mut writer = Writer::new();
    let base = writer.paragraph("a song", 14.0, 100.0, 1, false);
    assert!(!same(
        &base,
        &writer.paragraph("a song", 15.0, 100.0, 1, false)
    ));
    assert!(!same(
        &base,
        &writer.paragraph("a song", 14.0, 90.0, 1, false)
    ));
    assert!(!same(
        &base,
        &writer.paragraph("a song", 14.0, 100.0, 1, true)
    ));
    assert!(!same(
        &base,
        &writer.paragraph("a song", 14.0, 100.0, 2, false)
    ));
    assert!(!same(&base, &writer.line("a song", 14.0)));
}

#[test]
fn what_is_kept_is_bounded_and_long_texts_are_not_kept() {
    let mut writer = Writer::new();
    for n in 0..MAX_KEPT * 2 {
        writer.line(&format!("text {n}"), 12.0);
    }
    assert!(writer.kept.len() <= MAX_KEPT);
    let before = writer.kept.len();
    let long = "x".repeat(LONGEST_KEPT + 1);
    writer.line(&long, 12.0);
    assert_eq!(writer.kept.len(), before);
}

#[test]
fn a_kept_line_draws_as_a_new_one_does() {
    let (mut kept, mut fresh) = (Writer::new(), Writer::new());
    kept.line("MM", 14.0);
    let (mut a, mut b) = ([0u8; 64 * 32 * 4], [0u8; 64 * 32 * 4]);
    let ink = Color::rgb(255, 255, 255);
    let again = kept.line("MM", 14.0);
    kept.draw(&mut Canvas::new(&mut a, 64), &again, 2, 2, ink);
    let new = fresh.line("MM", 14.0);
    fresh.draw(&mut Canvas::new(&mut b, 64), &new, 2, 2, ink);
    assert_eq!(a, b);
}
