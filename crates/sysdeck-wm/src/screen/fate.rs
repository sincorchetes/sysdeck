//! What became of a window in a frame, told in a word for `SYSDECK_WM_TIMINGS`. The card says why
//! a plane refused an element only when it was asked; most of the time nothing asked it, and what
//! we know about that is here: the flags of the frame and the kind of the element.

use sysdeck_compositor::backend::drm::compositor::FrameFlags;
use sysdeck_compositor::backend::renderer::element::{
    Kind, RenderElementPresentationState, RenderElementState, RenderingReason,
};

/// Whether a plane could have been asked about an element at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Candidacy {
    /// The frame did not allow any plane but the one we draw in (HDR is converted by drawing).
    ScanoutOff,
    /// The element is not marked `ScanoutCandidate`: overlay planes are never tried for it. Only
    /// the bottom element of the frame, if it fills the screen, is tried on the primary plane, in
    /// any format outside HDR (`hdr::frame_flags`) and only if it has a buffer of its own (an
    /// element whose colors are converted has none; the card is not asked and gives no reason).
    /// `SYSDECK_WM_TIMINGS` says both: the format drawn into and whether the element had a buffer
    /// on the line of `handed`, the last buffer of the window on the line of its commits.
    NotMarked,
    /// A plane may be tried; if it was not, it was the place in the frame (something above or
    /// below it, a background that is not black) and the card does not say which.
    Marked,
}

impl Candidacy {
    /// `kind` is that of the element of the window in the frame, if it has one.
    pub fn of(flags: FrameFlags, kind: Option<Kind>) -> Self {
        if !flags.intersects(FrameFlags::ALLOW_SCANOUT) {
            Self::ScanoutOff
        } else if kind == Some(Kind::ScanoutCandidate) {
            Self::Marked
        } else {
            Self::NotMarked
        }
    }
}

/// What became of one element in a frame, in a word: shown by a plane with no drawing, drawn by
/// us (and why, if the card said, or else if we know), not visible, or not there.
pub fn word_for(state: Option<RenderElementState>, candidacy: Candidacy) -> &'static str {
    match state.map(|state| state.presentation_state) {
        Some(RenderElementPresentationState::ZeroCopy) => "zero_copy",
        Some(RenderElementPresentationState::Rendering {
            reason: Some(RenderingReason::FormatUnsupported),
        }) => "drawn_format_not_for_a_plane",
        Some(RenderElementPresentationState::Rendering {
            reason: Some(RenderingReason::ScanoutFailed),
        }) => "drawn_plane_refused_it",
        Some(RenderElementPresentationState::Rendering { reason: None }) => match candidacy {
            Candidacy::ScanoutOff => "drawn_scanout_off_for_the_frame",
            Candidacy::NotMarked => "drawn_not_marked_for_a_plane",
            Candidacy::Marked => "drawn",
        },
        Some(RenderElementPresentationState::Skipped) => "not_visible",
        None => "not_in_the_frame",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(presentation_state: RenderElementPresentationState) -> Option<RenderElementState> {
        Some(RenderElementState {
            visible_area: 100,
            presentation_state,
            needs_capture: false,
        })
    }

    #[test]
    fn what_became_of_a_window_is_told_in_a_word_with_the_reason_the_card_gave() {
        use RenderElementPresentationState::{Rendering, Skipped, ZeroCopy};
        let reason = |reason| shown(Rendering { reason });
        let marked = |state| word_for(state, Candidacy::Marked);
        assert_eq!(marked(shown(ZeroCopy)), "zero_copy");
        assert_eq!(marked(reason(None)), "drawn");
        assert_eq!(
            marked(reason(Some(RenderingReason::FormatUnsupported))),
            "drawn_format_not_for_a_plane"
        );
        assert_eq!(
            marked(reason(Some(RenderingReason::ScanoutFailed))),
            "drawn_plane_refused_it"
        );
        assert_eq!(marked(shown(Skipped)), "not_visible");
        assert_eq!(marked(None), "not_in_the_frame");
    }

    #[test]
    fn with_no_reason_from_the_card_the_word_says_what_we_know_of_the_frame() {
        use RenderElementPresentationState::Rendering;
        let drawn = shown(Rendering { reason: None });
        assert_eq!(
            word_for(drawn, Candidacy::ScanoutOff),
            "drawn_scanout_off_for_the_frame"
        );
        assert_eq!(
            word_for(drawn, Candidacy::NotMarked),
            "drawn_not_marked_for_a_plane"
        );
        assert_eq!(word_for(drawn, Candidacy::Marked), "drawn");
    }

    #[test]
    fn what_we_know_does_not_hide_what_the_card_said() {
        use RenderElementPresentationState::{Rendering, ZeroCopy};
        let refused = shown(Rendering {
            reason: Some(RenderingReason::ScanoutFailed),
        });
        assert_eq!(
            word_for(refused, Candidacy::NotMarked),
            "drawn_plane_refused_it"
        );
        assert_eq!(
            word_for(shown(ZeroCopy), Candidacy::ScanoutOff),
            "zero_copy"
        );
    }

    #[test]
    fn a_window_is_a_candidate_only_if_the_frame_allows_a_plane_and_the_element_is_marked() {
        let marked = Some(Kind::ScanoutCandidate);
        assert_eq!(
            Candidacy::of(FrameFlags::empty(), marked),
            Candidacy::ScanoutOff
        );
        assert_eq!(
            Candidacy::of(FrameFlags::DEFAULT, Some(Kind::Unspecified)),
            Candidacy::NotMarked
        );
        assert_eq!(
            Candidacy::of(FrameFlags::DEFAULT, None),
            Candidacy::NotMarked
        );
        assert_eq!(
            Candidacy::of(FrameFlags::DEFAULT, marked),
            Candidacy::Marked
        );
        // One kind of plane is enough for the frame to allow it.
        assert_eq!(
            Candidacy::of(FrameFlags::ALLOW_OVERLAY_PLANE_SCANOUT, marked),
            Candidacy::Marked
        );
    }
}
