use sysdeck_tray::{Address, Entry, Toggle};

use super::*;

fn entry(id: i32, kind: Kind, children: Vec<Entry>) -> Entry {
    Entry {
        id,
        label: String::new(),
        kind,
        enabled: true,
        toggle: None::<Toggle>,
        shortcut: String::new(),
        icon: None,
        lazy: false,
        children,
    }
}

/// A row, a separator and an entry with a submenu of two.
fn open() -> Open {
    let sub = vec![
        entry(5, Kind::Normal, vec![]),
        entry(6, Kind::Normal, vec![]),
    ];
    let root = entry(
        0,
        Kind::Normal,
        vec![
            entry(1, Kind::Normal, vec![]),
            entry(2, Kind::Separator, vec![]),
            entry(3, Kind::Normal, sub),
        ],
    );
    Open::new(
        Address::registered("org.a.A", ":1.1").unwrap(),
        "/M".into(),
        root,
    )
}

const SCREEN: (f32, f32) = (400.0, 300.0);

#[test]
fn the_first_panel_hangs_from_the_bar_where_the_icon_is() {
    let shape = Shape::new(&open(), &[100.0], SCREEN, 50.0);
    let panel = &shape.panels[0];
    assert_eq!(
        (panel.left, panel.top, panel.width),
        (50.0, HEIGHT as f32, 100.0)
    );
    assert_eq!(panel.height, PAD + ROW + SEPARATOR + ROW + PAD);
    assert_eq!(panel.rows[1].height, SEPARATOR);
}

#[test]
fn a_panel_that_would_leave_the_screen_is_moved_in() {
    let shape = Shape::new(&open(), &[100.0], SCREEN, 390.0);
    assert_eq!(shape.panels[0].left, 300.0);
    let shape = Shape::new(&open(), &[100.0], (400.0, 40.0), 10.0);
    assert!(shape.panels[0].top >= 0.0);
}

#[test]
fn a_submenu_opens_beside_its_entry_or_on_the_other_side() {
    let mut menu = open();
    menu.hover(0, 2);
    let beside = Shape::new(&menu, &[100.0, 80.0], SCREEN, 50.0);
    let (first, second) = (&beside.panels[0], &beside.panels[1]);
    assert_eq!(second.left, first.left + first.width - OVERLAP);
    assert_eq!(second.top, first.rows[2].top - PAD);
    let crowded = Shape::new(&menu, &[100.0, 80.0], SCREEN, 300.0);
    assert!(crowded.panels[1].left < crowded.panels[0].left);
}

#[test]
fn what_is_under_the_pointer_is_found_deepest_panel_first() {
    let mut menu = open();
    let shape = Shape::new(&menu, &[100.0], SCREEN, 50.0);
    let panel = &shape.panels[0];
    let (x, row) = (panel.left + 10.0, &panel.rows[0]);
    assert_eq!(
        shape.hit(x, row.top + 1.0),
        Hit::Entry { level: 0, index: 0 }
    );
    assert_eq!(
        shape.hit(x, panel.rows[1].top + 1.0),
        Hit::Entry { level: 0, index: 1 }
    );
    assert_eq!(shape.hit(x, panel.top + 1.0), Hit::Panel);
    assert_eq!(shape.hit(0.0, 0.0), Hit::Outside);
    assert_eq!(shape.hit(panel.left + panel.width, row.top), Hit::Outside);

    menu.hover(0, 2);
    let shape = Shape::new(&menu, &[100.0, 80.0], SCREEN, 50.0);
    let over = &shape.panels[1];
    // The two panels overlap by a little: the one on top wins.
    let (x, y) = (over.left + 1.0, over.rows[0].top + 1.0);
    assert_eq!(shape.hit(x, y), Hit::Entry { level: 1, index: 0 });
}

#[test]
fn a_press_is_on_the_left_or_the_right_half_of_the_panel() {
    let shape = Shape::new(&open(), &[100.0], SCREEN, 50.0);
    // The panel is from 50 to 150.
    assert_eq!(shape.side(0, 50.0), -1);
    assert_eq!(shape.side(0, 99.9), -1);
    assert_eq!(shape.side(0, 100.0), 1);
    assert_eq!(shape.side(0, 149.0), 1);
    assert_eq!(shape.side(5, 10.0), 1, "no such panel");
}
