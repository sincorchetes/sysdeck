//! What is done to an output when its state changes: try HDR on it, or put it back. It is written
//! against what an output answers (`Hdr10Output`), so that the order of the calls and what is undone
//! when one fails are tried with no card.

use sysdeck_compositor::backend::allocator::Fourcc;
use sysdeck_compositor::backend::drm::hdr::HdrOutput;

use super::state::{Event, State, Why, step};
use super::ten_bit;

/// The bits of each color that the connector is asked for: ten, as the format of the framebuffer.
/// More can make the driver fall to a subsampling of the chroma, or refuse the mode on HDMI.
pub const BITS: u8 = 10;

/// What an output must answer to be driven in HDR. A refusal is the text of the card.
pub trait Hdr10Output {
    /// The format of the framebuffer it was made with.
    fn format(&self) -> Fourcc;
    /// Tests, and sets for the next commit, the bits of each color of its connectors.
    fn use_max_bpc(&mut self, bits: Option<u8>) -> Result<(), String>;
    /// Tests, and sets for the next commit, the colorspace and the metadata of its connectors.
    fn use_hdr(&mut self, output: Option<HdrOutput>) -> Result<(), String>;
}

/// The new state of an output, and the lines of the log about it (one for each thing that went wrong).
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub state: State,
    pub notes: Vec<String>,
}

/// Carries out `event` on an output in `state`. `wanted` is what `wants_hdr` says of it now.
pub fn apply(
    state: State,
    event: Event,
    wanted: Option<HdrOutput>,
    output: &mut impl Hdr10Output,
) -> Outcome {
    let mut notes = Vec::new();
    let mut next = step(state, event, wanted.is_some());
    if next.put_back_to_sdr {
        put_back(output, &mut notes);
    }
    if next.try_hdr {
        let result = wanted.map_or(Event::TestFailed, |hdr| try_hdr(output, hdr, &mut notes));
        next = step(State::Trying, result, true);
        // What a new mode could not repeat was set for the one before: it does not stay.
        if state == State::Hdr && matches!(next.state, State::Refused(_)) {
            put_back(output, &mut notes);
        }
    }
    if let Some(why) = next.log_refusal {
        notes.push(refusal(why).to_owned());
    }
    Outcome {
        state: next.state,
        notes,
    }
}

/// What is given back when an output goes (its monitor is unplugged or turned off, or the compositor
/// ends) while it was in HDR or being tried: the card keeps what was set on a connector, and the next
/// one to use it would take it for how it always was. An output in SDR, or one that was refused (which
/// gave back what it had set when it was refused), has nothing to give back. The lines are for the log.
pub fn leave(state: State, output: &mut impl Hdr10Output) -> Vec<String> {
    let mut notes = Vec::new();
    if matches!(state, State::Hdr | State::Trying) {
        put_back(output, &mut notes);
    }
    notes
}

/// HDR is asked of the card in this order, and a step that fails undoes the one before.
fn try_hdr(output: &mut impl Hdr10Output, hdr: HdrOutput, notes: &mut Vec<String>) -> Event {
    if !ten_bit(output.format()) {
        notes.push("the card gave no framebuffer of ten bits".to_owned());
        return Event::TestFailed;
    }
    if let Err(error) = output.use_max_bpc(Some(BITS)) {
        notes.push(format!("max bpc {BITS} was refused: {error}"));
        return Event::TestFailed;
    }
    if let Err(error) = output.use_hdr(Some(hdr)) {
        notes.push(format!("the HDR colorspace was refused: {error}"));
        undo(output.use_max_bpc(None), "max bpc", notes);
        return Event::TestFailed;
    }
    Event::TestPassed
}

fn put_back(output: &mut impl Hdr10Output, notes: &mut Vec<String>) {
    undo(output.use_hdr(None), "the HDR colorspace", notes);
    undo(output.use_max_bpc(None), "max bpc", notes);
}

fn undo(result: Result<(), String>, what: &str, notes: &mut Vec<String>) {
    if let Err(error) = result {
        notes.push(format!("{what} was not given back: {error}"));
    }
}

/// The line of the log for a refusal, which is said once.
fn refusal(why: Why) -> &'static str {
    match why {
        Why::TestFailed => {
            "HDR was refused: the test of the commit failed, the output stays in SDR"
        }
        Why::ModesetFailed => "HDR was refused: the modeset failed, the output is back in SDR",
    }
}

#[cfg(test)]
mod tests;
