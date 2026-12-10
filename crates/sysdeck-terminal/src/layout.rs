//! How the panes of one tab are laid out: a binary tree of splits.
//!
//! Pure data and arithmetic, with no terminal in it, so it is tested on its own. The
//! tree only ever holds as many leaves as the workspace allows, which bounds its depth.

use ratatui::layout::Rect;

mod divider;

pub use divider::Path;

pub type PaneId = u32;

/// A split's whole length, in the parts its first side's share is counted in.
const WHOLE: u16 = 1000;

/// How a split divides its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Side by side: the first pane is on the left.
    Columns,
    /// One above the other: the first pane is on top.
    Rows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Leaf(PaneId),
    Split {
        direction: Direction,
        /// How much of the length the first side takes, out of [`WHOLE`].
        share: u16,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    /// The panes, in reading order.
    pub fn leaves(&self) -> Vec<PaneId> {
        match self {
            Node::Leaf(id) => vec![*id],
            Node::Split { first, second, .. } => {
                let mut ids = first.leaves();
                ids.extend(second.leaves());
                ids
            }
        }
    }

    /// Replaces `target` by a split of itself and `new`, which goes second. `false` if
    /// `target` is not in the tree.
    pub fn split(&mut self, target: PaneId, new: PaneId, direction: Direction) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split {
                    direction,
                    share: WHOLE / 2,
                    first: Box::new(Node::Leaf(target)),
                    second: Box::new(Node::Leaf(new)),
                };
                true
            }
            Node::Leaf(_) => false,
            Node::Split { first, second, .. } => {
                first.split(target, new, direction) || second.split(target, new, direction)
            }
        }
    }

    /// The tree without `target`: its sibling takes the space. `None` when `target` was
    /// the only pane.
    pub fn without(self, target: PaneId) -> Option<Node> {
        match self {
            Node::Leaf(id) if id == target => None,
            Node::Leaf(_) => Some(self),
            Node::Split {
                direction,
                share,
                first,
                second,
            } => match (first.without(target), second.without(target)) {
                (Some(first), Some(second)) => Some(Node::Split {
                    direction,
                    share,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (only, None) | (None, only) => only,
            },
        }
    }

    /// The area of every pane inside `area`. A split gives the first side its share
    /// rounded down, so the two always add up to the whole.
    pub fn rects(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match self {
            Node::Leaf(id) => vec![(*id, area)],
            Node::Split {
                direction,
                share,
                first,
                second,
            } => {
                let (a, b) = halves(area, *direction, *share);
                let mut all = first.rects(a);
                all.extend(second.rects(b));
                all
            }
        }
    }
}

fn halves(area: Rect, direction: Direction, share: u16) -> (Rect, Rect) {
    let part = |length: u16| {
        let cells = u32::from(length) * u32::from(share) / u32::from(WHOLE);
        u16::try_from(cells).unwrap_or(length).min(length)
    };
    match direction {
        Direction::Columns => {
            let left = part(area.width);
            (
                Rect {
                    width: left,
                    ..area
                },
                Rect {
                    x: area.x + left,
                    width: area.width - left,
                    ..area
                },
            )
        }
        Direction::Rows => {
            let top = part(area.height);
            (
                Rect {
                    height: top,
                    ..area
                },
                Rect {
                    y: area.y + top,
                    height: area.height - top,
                    ..area
                },
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(direction: Direction) -> Node {
        let mut tree = Node::Leaf(1);
        assert!(tree.split(1, 2, direction));
        tree
    }

    #[test]
    fn splitting_a_pane_puts_the_new_one_after_it() {
        let mut tree = two(Direction::Columns);
        assert!(tree.split(1, 3, Direction::Rows));
        assert_eq!(tree.leaves(), [1, 3, 2]);
    }

    #[test]
    fn splitting_a_pane_that_is_not_there_changes_nothing() {
        let mut tree = two(Direction::Rows);
        let before = tree.clone();
        assert!(!tree.split(9, 3, Direction::Rows));
        assert_eq!(tree, before);
    }

    #[test]
    fn removing_a_pane_gives_its_space_to_the_sibling() {
        let tree = two(Direction::Columns);
        assert_eq!(tree.clone().without(1), Some(Node::Leaf(2)));
        assert_eq!(tree.without(2), Some(Node::Leaf(1)));
    }

    #[test]
    fn removing_a_pane_in_a_deeper_tree_keeps_the_rest() {
        let mut tree = two(Direction::Columns);
        tree.split(2, 3, Direction::Rows);
        let tree = tree.without(2).unwrap();
        assert_eq!(tree.leaves(), [1, 3]);
    }

    #[test]
    fn removing_the_only_pane_leaves_nothing_and_an_unknown_one_leaves_the_tree() {
        assert_eq!(Node::Leaf(1).without(1), None);
        assert_eq!(Node::Leaf(1).without(2), Some(Node::Leaf(1)));
    }

    #[test]
    fn columns_share_the_width_and_keep_the_height() {
        let rects = two(Direction::Columns).rects(Rect::new(2, 1, 11, 6));
        assert_eq!(
            rects,
            [(1, Rect::new(2, 1, 5, 6)), (2, Rect::new(7, 1, 6, 6))]
        );
    }

    #[test]
    fn rows_share_the_height_and_keep_the_width() {
        let rects = two(Direction::Rows).rects(Rect::new(0, 0, 8, 7));
        assert_eq!(
            rects,
            [(1, Rect::new(0, 0, 8, 3)), (2, Rect::new(0, 3, 8, 4))]
        );
    }

    #[test]
    fn the_panes_always_fill_the_area_exactly() {
        let mut tree = two(Direction::Columns);
        tree.split(1, 3, Direction::Rows);
        tree.split(2, 4, Direction::Rows);
        let area = Rect::new(0, 0, 41, 23);
        let cells: u32 = tree
            .rects(area)
            .iter()
            .map(|(_, r)| u32::from(r.width) * u32::from(r.height))
            .sum();
        assert_eq!(cells, u32::from(area.width) * u32::from(area.height));
    }
}
