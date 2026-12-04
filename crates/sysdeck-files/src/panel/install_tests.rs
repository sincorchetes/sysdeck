use std::sync::Arc;

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;

use super::tests::{panel_on, press};
use crate::fake::{MemoryFs, dir, file};

#[test]
fn only_a_package_file_is_handed_over() {
    let disk = Arc::new(
        MemoryFs::default().folder("/d", vec![dir("a.deb"), file("b.deb", 1), file("c.txt", 1)]),
    );
    let mut panel = panel_on(&disk, "/d");
    for (moves, expected) in [(0, None), (1, Some("/d/b.deb")), (1, None)] {
        for _ in 0..moves {
            press(&mut panel, &disk, &[KeyCode::Char('j')]);
        }
        press(&mut panel, &disk, &[KeyCode::Char('i')]);
        assert_eq!(panel.take_package_file().as_deref(), expected);
        assert_eq!(panel.notice.is_some(), expected.is_none());
    }
}
