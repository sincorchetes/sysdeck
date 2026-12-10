//! The line between the two sides of a split: finding it under the pointer and moving it.

use ratatui::layout::{Position, Rect};

use super::{Direction, Node, WHOLE, halves};

/// Fewest cells a side is left with when its divider is moved: its borders and one inside.
const MIN_SIDE: u16 = 3;

/// The way from the root to a split: `false` into its first side, `true` into its second.
pub type Path = Vec<bool>;

impl Node {
    /// The split whose divider (the border of either side) is at `at`, the outermost if
    /// several meet there.
    pub fn divider_at(&self, area: Rect, at: Position) -> Option<Path> {
        let Node::Split {
            direction,
            share,
            first,
            second,
        } = self
        else {
            return None;
        };
        if !area.contains(at) {
            return None;
        }
        let (a, b) = halves(area, *direction, *share);
        let (here, edge) = match direction {
            Direction::Columns => (at.x, b.x),
            Direction::Rows => (at.y, b.y),
        };
        if here == edge || here.checked_add(1) == Some(edge) {
            return Some(Path::new());
        }
        let (side, node, part) = if a.contains(at) {
            (false, first, a)
        } else {
            (true, second, b)
        };
        let mut path = node.divider_at(part, at)?;
        path.insert(0, side);
        Some(path)
    }

    /// Moves the divider of the split at `path` to the pointer. A path that no longer
    /// leads to a split (a pane closed meanwhile) changes nothing.
    pub fn move_divider(&mut self, area: Rect, path: &[bool], to: Position) {
        let Node::Split {
            direction,
            share,
            first,
            second,
        } = self
        else {
            return;
        };
        if let Some((into_second, rest)) = path.split_first() {
            let (a, b) = halves(area, *direction, *share);
            if *into_second {
                second.move_divider(b, rest, to);
            } else {
                first.move_divider(a, rest, to);
            }
            return;
        }
        let (offset, length) = match direction {
            Direction::Columns => (to.x.saturating_sub(area.x), area.width),
            Direction::Rows => (to.y.saturating_sub(area.y), area.height),
        };
        if length < 2 * MIN_SIDE {
            return;
        }
        let cells = offset.clamp(MIN_SIDE, length - MIN_SIDE);
        // Rounded up, so that rounding down in `halves` gives back these same cells.
        let wanted = (u32::from(cells) * u32::from(WHOLE)).div_ceil(u32::from(length));
        *share = u16::try_from(wanted).unwrap_or(WHOLE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two columns, the second split in two rows.
    fn tree() -> Node {
        let mut tree = Node::Leaf(1);
        tree.split(1, 2, Direction::Columns);
        tree.split(2, 3, Direction::Rows);
        tree
    }

    const AREA: Rect = Rect::new(0, 0, 40, 20);

    fn width_of_first(tree: &Node) -> u16 {
        tree.rects(AREA)[0].1.width
    }

    #[test]
    fn either_border_between_two_sides_is_the_divider() {
        let found = |x, y| tree().divider_at(AREA, Position::new(x, y));
        assert_eq!(found(19, 5), Some(vec![]));
        assert_eq!(found(20, 5), Some(vec![]));
        assert_eq!(found(30, 9), Some(vec![true]));
        assert_eq!(found(30, 10), Some(vec![true]));
        assert_eq!(found(18, 5), None);
        assert_eq!(found(21, 5), None);
        assert_eq!(found(50, 5), None);
        assert_eq!(Node::Leaf(1).divider_at(AREA, Position::new(0, 0)), None);
    }

    #[test]
    fn the_divider_goes_exactly_where_the_pointer_is() {
        for column in MIN_SIDE..=AREA.width - MIN_SIDE {
            let mut tree = tree();
            tree.move_divider(AREA, &[], Position::new(column, 0));
            assert_eq!(width_of_first(&tree), column);
        }
    }

    #[test]
    fn neither_side_is_left_too_small() {
        let mut tree = tree();
        tree.move_divider(AREA, &[], Position::new(0, 0));
        assert_eq!(width_of_first(&tree), MIN_SIDE);
        tree.move_divider(AREA, &[], Position::new(200, 0));
        assert_eq!(width_of_first(&tree), AREA.width - MIN_SIDE);
    }

    #[test]
    fn an_inner_divider_moves_without_touching_the_outer_one() {
        let mut tree = tree();
        tree.move_divider(AREA, &[true], Position::new(30, 5));
        let rects = tree.rects(AREA);
        assert_eq!(rects[0].1.width, 20);
        assert_eq!((rects[1].1.height, rects[2].1.height), (5, 15));
    }

    #[test]
    fn a_path_to_no_split_and_an_area_too_small_change_nothing() {
        let mut changed = tree();
        changed.move_divider(AREA, &[false], Position::new(5, 5));
        changed.move_divider(Rect::new(0, 0, 5, 5), &[], Position::new(1, 1));
        assert_eq!(changed, tree());
    }
}
