//! What `apply` does on the card itself: the compositor of an output answers `Hdr10Output`, and the
//! monitor carries out the events of its HDR state. The calls are the fork's (`use_max_bpc`,
//! `use_hdr`); what is asked of them, and in which order, is `apply`'s and is tried there.

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::allocator::gbm::GbmAllocator;
use sysdeck_compositor::backend::drm::DrmDeviceFd;
use sysdeck_compositor::backend::drm::compositor::DrmCompositor;
use sysdeck_compositor::backend::drm::exporter::gbm::GbmFramebufferExporter;
use sysdeck_compositor::backend::drm::hdr::HdrOutput;
use sysdeck_compositor::desktop::utils::OutputPresentationFeedback;

use super::apply::{Hdr10Output, apply, leave};
use super::state::{Event, State};
use super::{driven_in_hdr, failure_is_the_modeset, frame_confirms_hdr};
use crate::color_management::describe_driven;
use crate::screen::tty::monitor::{Monitor, Scanout};

/// The compositor of one output of the card.
pub type Compositor = DrmCompositor<
    GbmAllocator<DrmDeviceFd>,
    GbmFramebufferExporter<DrmDeviceFd>,
    OutputPresentationFeedback,
    DrmDeviceFd,
>;

impl Hdr10Output for Compositor {
    fn format(&self) -> Fourcc {
        DrmCompositor::format(self)
    }

    fn use_max_bpc(&mut self, bits: Option<u8>) -> Result<(), String> {
        DrmCompositor::use_max_bpc(self, bits).map_err(|error| error.to_string())
    }

    fn use_hdr(&mut self, output: Option<HdrOutput>) -> Result<(), String> {
        DrmCompositor::use_hdr(self, output).map_err(|error| error.to_string())
    }
}

/// The first try of an output that was just made: HDR is asked of it if it is wanted. The lines
/// for the log come with the state.
pub fn first_try(scanout: &mut Scanout, wanted: Option<HdrOutput>) -> (State, Vec<String>) {
    let outcome =
        scanout.with_compositor(|compositor| apply(State::Sdr, Event::Plugged, wanted, compositor));
    (outcome.state, outcome.notes)
}

impl Monitor {
    /// Carries out `event` on the HDR of this monitor, and changes what the programs are told it
    /// shows. The lines of the log are written here.
    pub fn settle_hdr(&mut self, event: Event) {
        let wanted = self.hdr_wanted;
        let before = self.hdr;
        let outcome = self
            .scanout
            .with_compositor(|compositor| apply(before, event, wanted, compositor));
        for note in &outcome.notes {
            eprintln!("sysdeck-wm: {}: {note}", self.output.name());
        }
        self.hdr = outcome.state;
        describe_driven(&self.output, self.display.as_ref(), driven_in_hdr(self.hdr));
    }

    /// The monitor goes (unplugged, turned off, or the compositor ends): what HDR set on its connector
    /// is given back. The card cannot always say yes to a monitor that is no longer there: that is
    /// logged and nothing else is done about it.
    pub fn leave_hdr(&mut self) {
        let before = self.hdr;
        let notes = self
            .scanout
            .with_compositor(|compositor| leave(before, compositor));
        for note in &notes {
            eprintln!("sysdeck-wm: {}: {note}", self.output.name());
        }
        self.hdr = State::Sdr;
    }

    /// A frame that was queued is on the monitor: if it was in HDR, HDR is known to work.
    pub fn hdr_shown_once(&mut self) {
        self.hdr_confirmed = frame_confirms_hdr(self.hdr, self.hdr_confirmed);
    }

    /// The commit of a frame failed. In HDR, and before any frame was seen in it, the modeset is
    /// what the card refused: HDR is put back, once. Any other failure is not about HDR. True if
    /// the screens changed what they show.
    pub fn hdr_commit_failed(&mut self) -> bool {
        if !failure_is_the_modeset(self.hdr, self.hdr_confirmed) {
            return false;
        }
        self.settle_hdr(Event::ModesetFailed);
        self.dirty = true;
        true
    }
}
