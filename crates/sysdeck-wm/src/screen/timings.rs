//! How long composing each frame takes, to be measured and not felt. `frames` is the time of the
//! processor to prepare a frame; `gpu` is the time the card then takes to draw it, which is only
//! measured when asked for, since it makes the thread wait for the card at each frame.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use sysdeck_compositor::backend::renderer::element::{
    RenderElementPresentationState, RenderElementState, RenderingReason,
};

#[cfg(test)]
use super::samples::KEPT;
use super::samples::Samples;

#[derive(Default)]
pub struct Timings {
    last: Samples,
    /// From the frame handed to the card until the card says it has drawn it.
    gpu: Samples,
    measure_gpu: bool,
    composed: u64,
    scanned_out: u64,
    overlays: u64,
    waits: u64,
    longest_wait: Duration,
    /// When the first frame was handed to the kernel, and how many have been since.
    first: Option<Instant>,
    handed: u64,
    /// What became of the window with the keyboard in each frame, and why.
    window: BTreeMap<&'static str, u64>,
}

/// What became of one element in a frame, in a word: shown by a plane with no drawing, drawn by
/// us (and why, if the card said), not visible, or not there.
fn word_for(state: Option<RenderElementState>) -> &'static str {
    match state.map(|state| state.presentation_state) {
        Some(RenderElementPresentationState::ZeroCopy) => "zero_copy",
        Some(RenderElementPresentationState::Rendering {
            reason: Some(RenderingReason::FormatUnsupported),
        }) => "drawn_format_not_for_a_plane",
        Some(RenderElementPresentationState::Rendering {
            reason: Some(RenderingReason::ScanoutFailed),
        }) => "drawn_plane_refused_it",
        Some(RenderElementPresentationState::Rendering { reason: None }) => "drawn",
        Some(RenderElementPresentationState::Skipped) => "not_visible",
        None => "not_in_the_frame",
    }
}

impl Timings {
    /// Whether the time of the card is to be measured: it is not free, so only if asked.
    pub fn measuring_gpu(mut self, measure: bool) -> Self {
        self.measure_gpu = measure;
        self
    }

    pub fn measures_gpu(&self) -> bool {
        self.measure_gpu
    }

    /// The card took this long to draw a frame, counted from the moment it was handed to it.
    pub fn drawn_by_card(&mut self, took: Duration) {
        self.gpu.add(took);
    }

    /// The time of the card to draw a frame, in the words of `summary`.
    pub fn gpu_summary(&self) -> String {
        let spread = self.gpu.spread();
        format!(
            "gpu: frames {} median_us {} p99_us {} max_us {}",
            spread.count, spread.median_us, spread.p99_us, spread.max_us
        )
    }

    /// A frame was handed to the kernel, and this is what became of the window that has the
    /// keyboard in it.
    pub fn handed(&mut self, window: Option<RenderElementState>) {
        self.first.get_or_insert_with(Instant::now);
        self.handed = self.handed.saturating_add(1);
        let word = word_for(window);
        let counter = self.window.entry(word).or_insert(0);
        *counter = counter.saturating_add(1);
    }

    /// Milliseconds from the first frame handed to the last moment asked for.
    pub fn running_ms(&self) -> u64 {
        let elapsed = self.first.map_or(0, |first| first.elapsed().as_millis());
        u64::try_from(elapsed).unwrap_or(u64::MAX)
    }

    /// How many frames a second reached the kernel, and what became of the window with the
    /// keyboard in them.
    pub fn handed_summary(&self) -> String {
        let millis = self.running_ms().max(1);
        let tenths = self
            .handed
            .saturating_mul(10_000)
            .checked_div(millis)
            .unwrap_or(0);
        let window: Vec<String> = self
            .window
            .iter()
            .map(|(word, count)| format!("{word} {count}"))
            .collect();
        format!(
            "handed {} in {} ms = {}.{} per s; focused window: {}",
            self.handed,
            millis,
            tenths / 10,
            tenths % 10,
            if window.is_empty() {
                "none".to_owned()
            } else {
                window.join(", ")
            }
        )
    }

    /// The thread waited for the card to finish a frame, which the kernel could not be told to do.
    pub fn waited(&mut self, took: Duration) {
        self.waits = self.waits.saturating_add(1);
        self.longest_wait = self.longest_wait.max(took);
    }

    /// How a frame reached the screen: composed by us, or a program's own buffer shown by the
    /// primary plane with no drawing, plus the programs shown by planes of their own.
    pub fn plane(&mut self, scanned_out: bool, overlays: usize) {
        let counter = if scanned_out {
            &mut self.scanned_out
        } else {
            &mut self.composed
        };
        *counter = counter.saturating_add(1);
        let overlays = u64::try_from(overlays).unwrap_or(u64::MAX);
        self.overlays = self.overlays.saturating_add(overlays);
    }

    pub fn planes(&self) -> String {
        format!(
            "composed {} scanned_out {} overlay_elements {} waits {} longest_wait_us {}",
            self.composed,
            self.scanned_out,
            self.overlays,
            self.waits,
            self.longest_wait.as_micros()
        )
    }

    pub fn add(&mut self, took: Duration) {
        self.last.add(took);
    }

    pub fn summary(&self) -> String {
        let spread = self.last.spread();
        format!(
            "frames {} median_us {} p99_us {} max_us {}",
            spread.count, spread.median_us, spread.p99_us, spread.max_us
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_says_the_middle_the_tail_and_the_worst() {
        let mut timings = Timings::default();
        assert_eq!(timings.summary(), "frames 0 median_us 0 p99_us 0 max_us 0");
        for micros in (1..=101).rev() {
            timings.add(Duration::from_micros(micros));
        }
        assert_eq!(
            timings.summary(),
            "frames 101 median_us 51 p99_us 100 max_us 101"
        );
    }

    #[test]
    fn the_time_of_the_card_is_only_measured_when_asked_and_is_told_apart_from_ours() {
        let timings = Timings::default();
        assert!(!timings.measures_gpu());
        let mut timings = timings.measuring_gpu(true);
        assert!(timings.measures_gpu());
        assert_eq!(
            timings.gpu_summary(),
            "gpu: frames 0 median_us 0 p99_us 0 max_us 0"
        );
        for micros in [900, 1_000, 8_000] {
            timings.drawn_by_card(Duration::from_micros(micros));
        }
        assert_eq!(
            timings.gpu_summary(),
            "gpu: frames 3 median_us 1000 p99_us 1000 max_us 8000"
        );
        assert_eq!(timings.summary(), "frames 0 median_us 0 p99_us 0 max_us 0");
    }

    #[test]
    fn frames_are_told_apart_by_how_they_reached_the_screen() {
        let mut timings = Timings::default();
        timings.plane(false, 0);
        timings.plane(true, 2);
        timings.plane(true, 1);
        timings.waited(Duration::from_micros(300));
        timings.waited(Duration::from_micros(120));
        assert_eq!(
            timings.planes(),
            "composed 1 scanned_out 2 overlay_elements 3 waits 2 longest_wait_us 300"
        );
    }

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
        assert_eq!(word_for(shown(ZeroCopy)), "zero_copy");
        assert_eq!(word_for(reason(None)), "drawn");
        assert_eq!(
            word_for(reason(Some(RenderingReason::FormatUnsupported))),
            "drawn_format_not_for_a_plane"
        );
        assert_eq!(
            word_for(reason(Some(RenderingReason::ScanoutFailed))),
            "drawn_plane_refused_it"
        );
        assert_eq!(word_for(shown(Skipped)), "not_visible");
        assert_eq!(word_for(None), "not_in_the_frame");
    }

    #[test]
    fn the_frames_handed_are_counted_with_what_became_of_the_window_in_each() {
        let mut timings = Timings::default();
        assert_eq!(
            timings.handed_summary(),
            "handed 0 in 1 ms = 0.0 per s; focused window: none"
        );
        timings.handed(shown(RenderElementPresentationState::ZeroCopy));
        timings.handed(shown(RenderElementPresentationState::ZeroCopy));
        timings.handed(None);
        let summary = timings.handed_summary();
        assert!(summary.starts_with("handed 3 in "), "{summary}");
        assert!(
            summary.ends_with("focused window: not_in_the_frame 1, zero_copy 2"),
            "{summary}"
        );
    }

    #[test]
    fn the_time_running_counts_from_the_first_frame_handed() {
        let mut timings = Timings::default();
        assert_eq!(timings.running_ms(), 0);
        timings.handed(None);
        std::thread::sleep(Duration::from_millis(5));
        assert!(timings.running_ms() >= 5, "{}", timings.running_ms());
    }

    #[test]
    fn only_the_last_frames_are_kept() {
        let mut timings = Timings::default();
        timings.add(Duration::from_secs(1));
        for _ in 0..KEPT {
            timings.add(Duration::from_micros(2));
        }
        assert_eq!(
            timings.summary(),
            "frames 4096 median_us 2 p99_us 2 max_us 2"
        );
    }
}
