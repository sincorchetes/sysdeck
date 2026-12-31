//! What the primary plane needed and what the window with the keyboard brought, for
//! `SYSDECK_WM_TIMINGS`. The card never shows on a plane an element that has no buffer of its own
//! (one whose colors are converted by drawing). Outside HDR the primary plane takes a buffer of any
//! format (`hdr::frame_flags`); the format we draw into is kept on the line all the same, to compare
//! with the one of the window when a plane refuses it.

use std::collections::BTreeMap;

use sysdeck_compositor::backend::allocator::Format;

/// Different formats kept apart; more are counted together. A monitor draws into one format, and
/// another only after a change of mode or of HDR.
const KEPT: usize = 8;

#[derive(Default)]
pub struct FormatsSeen {
    /// The buffers we drew into, by format and modifier.
    drawn_into: BTreeMap<String, u64>,
    /// Frames whose buffer did not fit among the `KEPT`.
    drawn_into_other: u64,
    /// Frames where the element of the window with the keyboard had a buffer a plane could show.
    as_is: u64,
    /// Frames where it had none: its colors are converted by drawing.
    converted: u64,
}

/// A format and its modifier in words.
fn words(format: Format) -> String {
    format!("{}/{:?}", format.code, format.modifier)
}

fn add(counter: &mut u64) {
    *counter = counter.saturating_add(1);
}

impl FormatsSeen {
    /// A frame was drawn into a buffer of this format.
    pub fn drawn_into(&mut self, format: Format) {
        let key = words(format);
        if self.drawn_into.len() >= KEPT && !self.drawn_into.contains_key(&key) {
            return add(&mut self.drawn_into_other);
        }
        add(self.drawn_into.entry(key).or_insert(0));
    }

    /// The element of the window with the keyboard in a frame: whether it had a buffer of its own,
    /// if it was in the frame.
    pub fn window(&mut self, has_buffer: Option<bool>) {
        match has_buffer {
            Some(true) => add(&mut self.as_is),
            Some(false) => add(&mut self.converted),
            None => {}
        }
    }

    pub fn summary(&self) -> String {
        let mut drawn: Vec<String> = self
            .drawn_into
            .iter()
            .map(|(format, count)| format!("{format} {count}"))
            .collect();
        if self.drawn_into_other > 0 {
            drawn.push(format!("other {}", self.drawn_into_other));
        }
        let drawn = if drawn.is_empty() {
            "none".to_owned()
        } else {
            drawn.join(", ")
        };
        format!(
            "drawn into: {drawn}; focused element: as_is {} converted {}",
            self.as_is, self.converted
        )
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_compositor::backend::allocator::{Fourcc, Modifier};

    use super::*;

    fn format(code: Fourcc, modifier: Modifier) -> Format {
        Format { code, modifier }
    }

    #[test]
    fn nothing_is_said_before_a_frame() {
        assert_eq!(
            FormatsSeen::default().summary(),
            "drawn into: none; focused element: as_is 0 converted 0"
        );
    }

    #[test]
    fn the_buffers_drawn_into_are_counted_by_format_and_modifier() {
        let mut seen = FormatsSeen::default();
        let ten_bits = format(Fourcc::Xrgb2101010, Modifier::Linear);
        seen.drawn_into(ten_bits);
        seen.drawn_into(ten_bits);
        seen.drawn_into(format(Fourcc::Xrgb8888, Modifier::Linear));
        assert_eq!(
            seen.summary(),
            "drawn into: XR24/Linear 1, XR30/Linear 2; \
             focused element: as_is 0 converted 0"
        );
    }

    #[test]
    fn the_element_of_the_window_says_whether_a_plane_could_show_it() {
        let mut seen = FormatsSeen::default();
        seen.window(Some(true));
        seen.window(Some(true));
        seen.window(Some(false));
        seen.window(None);
        assert!(
            seen.summary()
                .ends_with("focused element: as_is 2 converted 1"),
            "{}",
            seen.summary()
        );
    }

    #[test]
    fn formats_past_the_kept_ones_are_counted_together() {
        let mut seen = FormatsSeen::default();
        let codes = [
            Fourcc::Xrgb8888,
            Fourcc::Argb8888,
            Fourcc::Xbgr8888,
            Fourcc::Abgr8888,
            Fourcc::Xrgb2101010,
            Fourcc::Argb2101010,
            Fourcc::Xbgr2101010,
            Fourcc::Abgr2101010,
            Fourcc::Rgb565,
            Fourcc::Bgr565,
        ];
        for code in codes {
            seen.drawn_into(format(code, Modifier::Linear));
        }
        // One that is already kept is still counted as itself.
        seen.drawn_into(format(Fourcc::Xrgb8888, Modifier::Linear));
        assert_eq!(seen.drawn_into.len(), KEPT);
        assert_eq!(seen.drawn_into_other, 2);
        assert_eq!(seen.drawn_into.get("XR24/Linear"), Some(&2));
    }
}
