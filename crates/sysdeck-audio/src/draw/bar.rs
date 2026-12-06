//! The bar that shows a volume.

/// Cells of the bar.
const CELLS: u32 = 20;

/// A bar for `percent` of a scale that ends at `top`: filled cells, then empty ones. The
/// mark of 100 % is the cell where the bar crosses it.
pub fn bar(percent: u32, top: u32) -> String {
    let filled = (percent.min(top) * CELLS + top / 2) / top;
    (0..CELLS)
        .map(|cell| {
            if cell < filled {
                '\u{2588}'
            } else {
                '\u{2591}'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_fills_in_proportion_and_never_overflows() {
        assert_eq!(bar(0, 150).chars().filter(|c| *c == '\u{2588}').count(), 0);
        assert_eq!(
            bar(150, 150).chars().filter(|c| *c == '\u{2588}').count(),
            20
        );
        assert_eq!(bar(900, 150).chars().count(), 20);
        let half = bar(75, 150);
        assert_eq!(half.chars().filter(|c| *c == '\u{2588}').count(), 10);
    }
}
