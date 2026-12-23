//! Moving the selection over the keys with the arrows. The selection is the index of a key of
//! [`BASIC`]; it never leaves the grid and never wraps: at an edge it stays where it is.

use super::BASIC;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The key that has the cell `col`, `row` of the grid under it, if there is one.
fn key_at(col: u8, row: u8) -> Option<usize> {
    BASIC.iter().position(|key| {
        key.row == row
            && col
                .checked_sub(key.col)
                .is_some_and(|inside| inside < key.span)
    })
}

/// The key after `from` in the direction `way`: the one that has the neighbouring cell of the left
/// column of `from` (a wide key goes up and down by its first column, and right from its last).
/// `from` stays when there is none, and a number that is not a key is taken for the first one.
pub fn step(from: usize, way: Way) -> usize {
    let Some(here) = BASIC.get(from) else {
        return 0;
    };
    let cell = match way {
        Way::Left => here.col.checked_sub(1).map(|col| (col, here.row)),
        Way::Right => here.col.checked_add(here.span).map(|col| (col, here.row)),
        Way::Up => here.row.checked_sub(1).map(|row| (here.col, row)),
        Way::Down => here.row.checked_add(1).map(|row| (here.col, row)),
    };
    cell.and_then(|(col, row)| key_at(col, row)).unwrap_or(from)
}
