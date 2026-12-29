//! Lines of boxes and blocks, drawn as rectangles: a font's glyph does not fill the cell, which
//! leaves gaps between one cell and the next.

/// A rectangle inside a cell, in parts of the cell: left, top, width, height.
pub type Part = (f32, f32, f32, f32);

/// The arms of a line character: up, down, left, right.
fn arms(c: char) -> Option<[bool; 4]> {
    let (n, y) = (false, true);
    let found = match c {
        '─' => [n, n, y, y],
        '│' => [y, y, n, n],
        '┌' | '╭' => [n, y, n, y],
        '┐' | '╮' => [n, y, y, n],
        '└' | '╰' => [y, n, n, y],
        '┘' | '╯' => [y, n, y, n],
        '├' => [y, y, n, y],
        '┤' => [y, y, y, n],
        '┬' => [n, y, y, y],
        '┴' => [y, n, y, y],
        '┼' => [y, y, y, y],
        _ => return None,
    };
    Some(found)
}

fn lines(c: char, width: f32, height: f32) -> Option<Vec<Part>> {
    let [up, down, left, right] = arms(c)?;
    let thick = (width / 8.0).round().max(1.0);
    let (across, tall) = (thick / width, thick / height);
    let x = ((width - thick) / 2.0).floor() / width;
    let y = ((height - thick) / 2.0).floor() / height;
    let parts = [
        (up, (x, 0.0, across, y + tall)),
        (down, (x, y, across, 1.0 - y)),
        (left, (0.0, y, x + across, tall)),
        (right, (x, y, 1.0 - x, tall)),
    ];
    Some(
        parts
            .into_iter()
            .filter_map(|(on, p)| on.then_some(p))
            .collect(),
    )
}

/// The part of the cell a block character fills.
fn block(c: char) -> Option<Part> {
    const EIGHTHS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    if let Some(at) = EIGHTHS.iter().position(|b| *b == c) {
        let tall = (at + 1) as f32 / 8.0;
        return Some((0.0, 1.0 - tall, 1.0, tall));
    }
    match c {
        '▀' => Some((0.0, 0.0, 1.0, 0.5)),
        '▌' => Some((0.0, 0.0, 0.5, 1.0)),
        '▐' => Some((0.5, 0.0, 0.5, 1.0)),
        _ => None,
    }
}

/// Whether `parts` has rectangles for this text, found without building them.
pub fn is_drawn(text: &str) -> bool {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => block(c).is_some() || arms(c).is_some(),
        _ => false,
    }
}

/// The rectangles that draw this text in a cell of this size, if it is drawn that way.
pub fn parts(text: &str, width: f32, height: f32) -> Option<Vec<Part>> {
    let mut chars = text.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    block(c)
        .map(|part| vec![part])
        .or_else(|| lines(c, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_reach_the_edges_they_join() {
        let across = parts("─", 9.0, 18.0).unwrap();
        let left = across[0];
        let right = across[1];
        assert_eq!(left.0, 0.0);
        assert!((right.0 + right.2 - 1.0).abs() < 1e-6);
        let tall = parts("│", 9.0, 18.0).unwrap();
        assert_eq!(tall[0].1, 0.0);
        assert!((tall[1].1 + tall[1].3 - 1.0).abs() < 1e-6);
        assert_eq!(parts("┼", 9.0, 18.0).unwrap().len(), 4);
        assert_eq!(parts("╭", 9.0, 18.0), parts("┌", 9.0, 18.0));
    }

    // The four arms of a line character in a cell of 8 by 16, each as parts of the cell.
    const UP: Part = (0.375, 0.0, 0.125, 0.5);
    const DOWN: Part = (0.375, 0.4375, 0.125, 0.5625);
    const LEFT: Part = (0.0, 0.4375, 0.5, 0.0625);
    const RIGHT: Part = (0.375, 0.4375, 0.625, 0.0625);

    #[test]
    fn every_line_character_has_the_arms_it_looks_like() {
        let table: [(&str, &[Part]); 17] = [
            ("─", &[LEFT, RIGHT]),
            ("│", &[UP, DOWN]),
            ("┌", &[DOWN, RIGHT]),
            ("╭", &[DOWN, RIGHT]),
            ("┐", &[DOWN, LEFT]),
            ("╮", &[DOWN, LEFT]),
            ("└", &[UP, RIGHT]),
            ("╰", &[UP, RIGHT]),
            ("┘", &[UP, LEFT]),
            ("╯", &[UP, LEFT]),
            ("├", &[UP, DOWN, RIGHT]),
            ("┤", &[UP, DOWN, LEFT]),
            ("┬", &[DOWN, LEFT, RIGHT]),
            ("┴", &[UP, LEFT, RIGHT]),
            ("┼", &[UP, DOWN, LEFT, RIGHT]),
            ("█", &[(0.0, 0.0, 1.0, 1.0)]),
            ("▄", &[(0.0, 0.5, 1.0, 0.5)]),
        ];
        for (text, arms) in table {
            assert_eq!(parts(text, 8.0, 16.0).unwrap(), arms, "{text}");
        }
    }

    #[test]
    fn a_thicker_cell_gets_a_thicker_line() {
        let across = parts("│", 16.0, 16.0).unwrap();
        // Two pixels of sixteen, centered: from the seventh.
        assert_eq!(across[0].0, 7.0 / 16.0);
        assert_eq!(across[0].2, 2.0 / 16.0);
    }

    #[test]
    fn the_blocks_of_a_half_and_of_an_eighth_fill_their_share() {
        assert_eq!(parts("▀", 8.0, 16.0), Some(vec![(0.0, 0.0, 1.0, 0.5)]));
        assert_eq!(parts("▌", 8.0, 16.0), Some(vec![(0.0, 0.0, 0.5, 1.0)]));
        assert_eq!(parts("▐", 8.0, 16.0), Some(vec![(0.5, 0.0, 0.5, 1.0)]));
        for (at, text) in "▁▂▃▄▅▆▇█".chars().enumerate() {
            let tall = (at + 1) as f32 / 8.0;
            let found = parts(&text.to_string(), 8.0, 16.0);
            assert_eq!(found, Some(vec![(0.0, 1.0 - tall, 1.0, tall)]), "{text}");
        }
    }

    #[test]
    fn blocks_fill_their_share() {
        assert_eq!(parts("█", 9.0, 18.0), Some(vec![(0.0, 0.0, 1.0, 1.0)]));
        assert_eq!(parts("▄", 9.0, 18.0), Some(vec![(0.0, 0.5, 1.0, 0.5)]));
    }

    #[test]
    fn other_text_is_left_to_the_font() {
        for text in ["a", "世", "", "──"] {
            assert_eq!(parts(text, 9.0, 18.0), None, "{text:?}");
        }
    }

    #[test]
    fn is_drawn_agrees_with_parts() {
        for text in ["a", "世", "", "──", "─", "┼", "█", "▁", "▀", "╭"] {
            assert_eq!(is_drawn(text), parts(text, 9.0, 18.0).is_some(), "{text:?}");
        }
    }
}
