//! A part of a picture: the window of a screenshot of a window, cut before the file is written, so
//! that the file holds nothing else of the screen (audit of 2026-12-30, S-12).

/// Bytes of a pixel: red, green, blue and alpha.
const PIXEL: usize = 4;

/// The part `[x, y, w, h]` of a picture of `width` by `height`, kept inside it. `None` if nothing
/// of it is inside, or the pixels are not as many as the size says.
pub fn cut(width: u32, height: u32, pixels: &[u8], area: [u32; 4]) -> Option<(u32, u32, Vec<u8>)> {
    let [x, y, w, h] = area;
    let w = w.min(width.checked_sub(x)?);
    let h = h.min(height.checked_sub(y)?);
    let row = usize::try_from(width).ok()?.checked_mul(PIXEL)?;
    if w == 0 || h == 0 || pixels.len() != row.checked_mul(usize::try_from(height).ok()?)? {
        return None;
    }
    let to = |n: u32| usize::try_from(n).ok();
    let (x, y, columns, lines) = (to(x)?, to(y)?, to(w)?, to(h)?);
    let start = x.checked_mul(PIXEL)?;
    let end = x.checked_add(columns)?.checked_mul(PIXEL)?;
    let mut part = Vec::with_capacity(columns.checked_mul(lines)?.checked_mul(PIXEL)?);
    for line in pixels.chunks_exact(row).skip(y).take(lines) {
        part.extend_from_slice(line.get(start..end)?);
    }
    Some((w, h, part))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_cut_out_of_the_picture_before_it_is_handed_over() {
        // 3x2 pixels, each byte the index of its pixel.
        let pixels: Vec<u8> = (0..6).flat_map(|n| [n; 4]).collect();
        let (w, h, part) = cut(3, 2, &pixels, [1, 0, 2, 2]).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(part, [[1; 4], [2; 4], [4; 4], [5; 4]].concat());
        // What goes past the edge is left out; what is all outside is nothing.
        let (w, h, part) = cut(3, 2, &pixels, [2, 1, 9, 9]).unwrap();
        assert_eq!((w, h, part), (1, 1, vec![5; 4]));
        assert_eq!(cut(3, 2, &pixels, [3, 0, 1, 1]), None);
        assert_eq!(cut(3, 2, &pixels, [0, 2, 1, 1]), None);
        assert_eq!(cut(3, 2, &pixels, [0, 0, 0, 1]), None);
        assert_eq!(cut(3, 2, &pixels, [0, 0, 1, 0]), None);
        // Pixels that are not as many as the size are not cut.
        let short = pixels.get(..20).unwrap();
        assert_eq!(cut(3, 2, short, [0, 0, 1, 1]), None);
        let (w, h, whole) = cut(3, 2, &pixels, [0, 0, 3, 2]).unwrap();
        assert_eq!((w, h, whole), (3, 2, pixels));
    }
}
