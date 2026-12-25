//! Making tiled windows larger and smaller, with the keyboard or by holding one with the
//! pointer (the main modifier and the right button, as in i3 and sway). What the tree does with
//! the space is in `sysdeck-wm-tree`; this only says how much and which edge.

use sysdeck_compositor::utils::{Logical, Point};
use sysdeck_wm_tree::{Direction, WindowId};

use crate::floating::{Drag, DragKind};
use crate::probe::ResizeProbe;
use crate::state::State;

/// How far a key moves an edge, in pixels.
const KEY_STEP: u32 = 50;

/// What the compositor keeps to resize tiled windows.
#[derive(Default)]
pub struct TileResize {
    /// Whether the direction keys resize, with nothing held (`Action::ResizeMode`).
    pub mode: bool,
    /// Whether the pointer shows that an edge can be taken, so it is put back when it leaves.
    pub edge_cursor: bool,
}

impl State {
    /// The key of resizing: the focused window grows towards a side.
    pub fn resize_tiled_by_key(&mut self, direction: Direction) {
        if let Some(area) = self.work_area() {
            self.desktop.resize_towards(direction, KEY_STEP, area);
        }
    }

    /// Takes hold of a tiled window by the edges nearest to the pointer. False for one that is
    /// not tiled.
    pub fn start_tile_drag(
        &mut self,
        window: WindowId,
        button: u32,
        at: Point<f64, Logical>,
    ) -> bool {
        if self.desktop.floating_area(window).is_some() {
            return false;
        }
        let placed = self.scene().windows;
        let Some(area) = placed.iter().find(|p| p.window == window).map(|p| p.area) else {
            return false;
        };
        let middle = |start: i32, length: u32| f64::from(start) + f64::from(length) / 2.0;
        let horizontal = if at.x < middle(area.x, area.width) {
            Direction::Left
        } else {
            Direction::Right
        };
        let vertical = if at.y < middle(area.y, area.height) {
            Direction::Up
        } else {
            Direction::Down
        };
        self.drag = Some(Drag {
            window,
            kind: DragKind::Tile(Some(horizontal), Some(vertical)),
            button,
            from: at,
            area,
            wanted: None,
            probe: ResizeProbe::default(),
        });
        true
    }

    /// The pointer moved while a tiled window is held: its edges follow, as far as they can.
    /// False if what is held is not one.
    pub fn resize_tiles(&mut self, to: Point<f64, Logical>) -> bool {
        let Some(DragKind::Tile(horizontal, vertical)) = self.drag.as_ref().map(|drag| drag.kind)
        else {
            return false;
        };
        self.follow_edges(horizontal, vertical, to);
        true
    }

    fn follow_edges(
        &mut self,
        horizontal: Option<Direction>,
        vertical: Option<Direction>,
        to: Point<f64, Logical>,
    ) {
        let (Some(area), Some(drag)) = (self.work_area(), self.drag.as_mut()) else {
            return;
        };
        // A conversion from a float saturates. What is left of a pixel is kept for the next move.
        let (right, down) = ((to.x - drag.from.x) as i32, (to.y - drag.from.y) as i32);
        drag.from = (
            drag.from.x + f64::from(right),
            drag.from.y + f64::from(down),
        )
            .into();
        let mut moved = false;
        for (edge, pixels) in [(horizontal, right), (vertical, down)] {
            let Some(edge) = edge else {
                continue;
            };
            // With no neighbor on that side, the opposite edge goes along with the pointer.
            moved |= pixels != 0
                && (self.desktop.resize_edge(edge, pixels, area)
                    || self.desktop.resize_edge(edge.opposite(), pixels, area));
        }
        if moved {
            self.arrange();
        }
    }
}
