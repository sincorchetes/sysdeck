//! Moving the selection over the keys with the arrows. The selection is the index of a key (see
//! [`KEYS`](super::KEYS)); it never leaves the grid of the arrangement and never wraps: at an edge,
//! or where the cell next to it has no key, it stays where it is.

use super::Arrangement;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The key that has the cell `col`, `row` of the grid of `arrangement` under it, if there is one.
fn key_at(arrangement: Arrangement, col: u8, row: u8) -> Option<usize> {
    (0..arrangement.keys()).find(|&index| {
        arrangement.cell(index).is_some_and(|cell| {
            cell.row == row
                && col
                    .checked_sub(cell.col)
                    .is_some_and(|inside| inside < cell.span)
        })
    })
}

/// The key after `from` in the direction `way`: the one that has the neighbouring cell of the left
/// column of `from` (a wide key goes up and down by its first column, and right from its last).
/// `from` stays when there is none, and a number that is not a key of the arrangement is taken
/// for the first one.
pub fn step(from: usize, way: Way, arrangement: Arrangement) -> usize {
    let Some(here) = arrangement.cell(from) else {
        return 0;
    };
    let cell = match way {
        Way::Left => here.col.checked_sub(1).map(|col| (col, here.row)),
        Way::Right => here.col.checked_add(here.span).map(|col| (col, here.row)),
        Way::Up => here.row.checked_sub(1).map(|row| (here.col, row)),
        Way::Down => here.row.checked_add(1).map(|row| (here.col, row)),
    };
    cell.and_then(|(col, row)| key_at(arrangement, col, row))
        .unwrap_or(from)
}
