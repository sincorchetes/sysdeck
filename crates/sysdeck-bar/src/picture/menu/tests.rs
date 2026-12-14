use sysdeck_look::{LATTE, MOCHA};
use sysdeck_tray::{Address, Entry};

use super::*;
use crate::menu::Hit;

fn entry(id: i32, label: &str) -> Entry {
    Entry {
        id,
        label: label.to_owned(),
        kind: Kind::Normal,
        enabled: true,
        toggle: None,
        children: Vec::new(),
    }
}

fn open() -> Open {
    let root = Entry {
        children: vec![entry(1, "Open"), entry(2, "Quit")],
        ..entry(0, "")
    };
    Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/M".into(),
        root,
    )
}

const WIDE: u32 = 300;
const HIGH: u32 = 200;

fn drawn(colors: sysdeck_look::Colors, open: &Open) -> (Vec<u8>, Shape) {
    let mut pixels = vec![0xAA; (WIDE * HIGH * 4) as usize];
    let mut canvas = Canvas::new(&mut pixels, WIDE);
    let shape = Painter::new(colors).menu(&mut canvas, open, (WIDE as f32, HIGH as f32), 20.0);
    (pixels, shape)
}

fn at(pixels: &[u8], x: f32, y: f32) -> [u8; 4] {
    let start = (y as usize * WIDE as usize + x as usize) * 4;
    pixels[start..start + 4].try_into().unwrap()
}

fn bgr(rgb: sysdeck_look::Rgb) -> [u8; 3] {
    [rgb.2, rgb.1, rgb.0]
}

#[test]
fn what_is_not_a_panel_is_left_clear_and_the_panel_wears_the_profile() {
    let (pixels, shape) = drawn(MOCHA, &open());
    assert_eq!(at(&pixels, 0.0, 150.0), [0; 4]);
    let panel = &shape.panels[0];
    let edge = at(&pixels, panel.left + 40.0, panel.top);
    assert_eq!(edge[..3], bgr(MOCHA.accent));
    let inside = at(&pixels, panel.left + panel.width - 5.0, panel.top + 8.0);
    assert_eq!(inside[..3], bgr(MOCHA.base));
}

#[test]
fn another_profile_gives_other_colors() {
    let (dark, shape) = drawn(MOCHA, &open());
    let (light, _) = drawn(LATTE, &open());
    let panel = &shape.panels[0];
    let (x, y) = (panel.left + panel.width - 5.0, panel.top + 8.0);
    assert_ne!(at(&dark, x, y), at(&light, x, y));
    assert_eq!(at(&light, x, y)[..3], bgr(LATTE.base));
}

#[test]
fn the_chosen_entry_is_marked_with_the_accent() {
    let mut menu = open();
    menu.hover(0, 1);
    let (pixels, shape) = drawn(MOCHA, &menu);
    let panel = &shape.panels[0];
    let (x, first, second) = (
        panel.left + panel.width - 6.0,
        &panel.rows[0],
        &panel.rows[1],
    );
    assert_eq!(at(&pixels, x, second.top + 2.0)[..3], bgr(MOCHA.accent));
    assert_eq!(at(&pixels, x, first.top + 2.0)[..3], bgr(MOCHA.base));
    assert_eq!(
        shape.hit(x, second.top + 2.0),
        Hit::Entry { level: 0, index: 1 }
    );
}

#[test]
fn a_long_label_does_not_make_the_panel_wider_than_the_limit() {
    let root = Entry {
        children: vec![entry(1, &"w".repeat(120))],
        ..entry(0, "")
    };
    let open = Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/M".into(),
        root,
    );
    let (_, shape) = drawn(MOCHA, &open);
    assert!(shape.panels[0].width <= WIDEST + 2.0 * SIDE + MARK + ARROW);
}
