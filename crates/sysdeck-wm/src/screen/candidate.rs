//! Which windows a plane of the card may show with no drawing. The `DrmCompositor` asks the overlay
//! planes only for an element marked `Kind::ScanoutCandidate`; a window over the whole screen is
//! marked, with all its surfaces (a player's video is often a subsurface), and nothing else is: a
//! window among others would take a plane for little, and a plane that refuses it costs a test commit.
//!
//! In HDR no plane is allowed at all (`tty::hdr::frame_flags`), so the mark changes nothing there.

use sysdeck_compositor::backend::renderer::element::Kind;
use sysdeck_wm_tree::Placement;

/// The kind of the elements of a window placed so.
pub fn kind_of(placed: &Placement) -> Kind {
    if placed.fullscreen {
        Kind::ScanoutCandidate
    } else {
        Kind::Unspecified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sysdeck_wm_tree::{Rect, WindowId};

    fn placed(focused: bool, floating: bool, fullscreen: bool) -> Placement {
        Placement {
            window: WindowId(1),
            area: Rect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            focused,
            floating,
            fullscreen,
        }
    }

    #[test]
    fn a_window_over_the_whole_screen_may_go_to_a_plane_with_or_without_the_keyboard() {
        assert_eq!(kind_of(&placed(true, false, true)), Kind::ScanoutCandidate);
        assert_eq!(kind_of(&placed(false, false, true)), Kind::ScanoutCandidate);
    }

    #[test]
    fn a_window_among_others_is_drawn() {
        for (focused, floating) in [(true, false), (false, false), (true, true), (false, true)] {
            assert_eq!(
                kind_of(&placed(focused, floating, false)),
                Kind::Unspecified,
                "focused {focused} floating {floating}"
            );
        }
    }
}
