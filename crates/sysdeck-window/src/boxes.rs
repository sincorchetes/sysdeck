//! Lines of boxes and blocks, drawn as rectangles: a font's glyph does not fill the cell, which
//! leaves gaps between one cell and the next.

/// A rectangle inside a cell, in parts of the cell: left, top, width, height.
pub type Part = (f32, f32, f32, f32);

/// The arms of a line character: up, down, left, right.
fn arms(c: char) -> Option<[bool; 4]> {
    let (up, down, left, right) = (1, 2, 4, 8);
    let found = match c {
        '─' => left | right,
        '│' => up | down,
        '┌' | '╭' => down | right,
        '┐' | '╮' => down | left,
        '└' | '╰' => up | right,
        '┘' | '╯' => up | left,
        '├' => up | down | right,
        '┤' => up | down | left,
        '┬' => down | left | right,
        '┴' => up | left | right,
        '┼' => up | down | left | right,
        _ => return None,
    };
    Some([up, down, left, right].map(|arm| found & arm != 0))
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
