use sysdeck_compositor::backend::drm::hdr::HdrOutput;

use super::*;

#[derive(Default)]
struct Fake {
    format: Option<Fourcc>,
    refuse_bits: bool,
    refuse_hdr: bool,
    refuse_undo: bool,
    calls: Vec<String>,
}

impl Fake {
    fn ten_bits() -> Self {
        Self {
            format: Some(Fourcc::Xrgb2101010),
            ..Self::default()
        }
    }
}

impl Hdr10Output for Fake {
    fn format(&self) -> Fourcc {
        self.format.unwrap_or(Fourcc::Xrgb8888)
    }

    fn use_max_bpc(&mut self, bits: Option<u8>) -> Result<(), String> {
        self.calls.push(format!("bpc {bits:?}"));
        if bits.is_some() && self.refuse_bits || bits.is_none() && self.refuse_undo {
            return Err("no".to_owned());
        }
        Ok(())
    }

    fn use_hdr(&mut self, output: Option<HdrOutput>) -> Result<(), String> {
        self.calls.push(format!("hdr {}", output.is_some()));
        if output.is_some() && self.refuse_hdr || output.is_none() && self.refuse_undo {
            return Err("no".to_owned());
        }
        Ok(())
    }
}

fn note(done: &Outcome, at: usize) -> &str {
    done.notes.get(at).map_or("", String::as_str)
}

fn hdr() -> Option<HdrOutput> {
    Some(HdrOutput::hdr10(600.0, 0.0))
}

#[test]
fn a_monitor_that_takes_it_is_tried_in_order_and_ends_in_hdr() {
    let mut output = Fake::ten_bits();
    let done = apply(State::Sdr, Event::Plugged, hdr(), &mut output);
    assert_eq!(
        done,
        Outcome {
            state: State::Hdr,
            notes: vec![]
        }
    );
    assert_eq!(output.calls, ["bpc Some(10)", "hdr true"]);
}

#[test]
fn a_monitor_that_is_not_wanted_is_not_touched() {
    let mut output = Fake::ten_bits();
    let done = apply(State::Sdr, Event::Plugged, None, &mut output);
    assert_eq!(
        done,
        Outcome {
            state: State::Sdr,
            notes: vec![]
        }
    );
    assert!(output.calls.is_empty());
}

#[test]
fn a_framebuffer_of_eight_bits_is_refused_before_the_card_is_asked_anything() {
    let mut output = Fake::default();
    let done = apply(State::Sdr, Event::Plugged, hdr(), &mut output);
    assert_eq!(done.state, State::Refused(Why::TestFailed));
    assert!(output.calls.is_empty());
    assert_eq!(done.notes.len(), 2);
    assert!(note(&done, 0).contains("ten bits"));
    assert!(note(&done, 1).contains("test of the commit"));
}

#[test]
fn bits_that_the_connector_refuses_end_the_try_with_nothing_to_undo() {
    let mut output = Fake {
        refuse_bits: true,
        ..Fake::ten_bits()
    };
    let done = apply(State::Sdr, Event::Plugged, hdr(), &mut output);
    assert_eq!(done.state, State::Refused(Why::TestFailed));
    assert_eq!(output.calls, ["bpc Some(10)"]);
    assert!(note(&done, 0).contains("max bpc 10 was refused: no"));
}

#[test]
fn a_colorspace_that_is_refused_gives_the_bits_back() {
    let mut output = Fake {
        refuse_hdr: true,
        ..Fake::ten_bits()
    };
    let done = apply(State::Sdr, Event::Plugged, hdr(), &mut output);
    assert_eq!(done.state, State::Refused(Why::TestFailed));
    assert_eq!(output.calls, ["bpc Some(10)", "hdr true", "bpc None"]);
    assert!(note(&done, 0).contains("colorspace was refused"));
}

#[test]
fn a_modeset_that_fails_in_hdr_puts_everything_back_and_says_it_once() {
    let mut output = Fake::ten_bits();
    let done = apply(State::Hdr, Event::ModesetFailed, None, &mut output);
    assert_eq!(done.state, State::Refused(Why::ModesetFailed));
    assert_eq!(output.calls, ["hdr false", "bpc None"]);
    assert_eq!(done.notes.len(), 1);
    assert!(note(&done, 0).contains("modeset failed"));
    let again = apply(done.state, Event::ModesetFailed, None, &mut output);
    assert_eq!(
        again,
        Outcome {
            state: done.state,
            notes: vec![]
        }
    );
}

#[test]
fn what_cannot_be_given_back_is_in_the_notes() {
    let mut output = Fake {
        refuse_undo: true,
        ..Fake::ten_bits()
    };
    let done = apply(State::Hdr, Event::ModesetFailed, None, &mut output);
    assert_eq!(done.state, State::Refused(Why::ModesetFailed));
    assert_eq!(done.notes.len(), 3);
    assert!(note(&done, 0).contains("the HDR colorspace was not given back: no"));
    assert!(note(&done, 1).contains("max bpc was not given back: no"));
}

#[test]
fn a_new_mode_is_tried_again_and_a_failure_puts_back_what_the_old_mode_set() {
    let mut output = Fake::ten_bits();
    let done = apply(State::Hdr, Event::ModeChanged, hdr(), &mut output);
    assert_eq!(done.state, State::Hdr);
    assert_eq!(output.calls, ["bpc Some(10)", "hdr true"]);

    let mut refusing = Fake {
        refuse_hdr: true,
        ..Fake::ten_bits()
    };
    let done = apply(State::Hdr, Event::ModeChanged, hdr(), &mut refusing);
    assert_eq!(done.state, State::Refused(Why::TestFailed));
    assert_eq!(
        refusing.calls,
        [
            "bpc Some(10)",
            "hdr true",
            "bpc None",
            "hdr false",
            "bpc None"
        ]
    );
}

#[test]
fn a_new_mode_that_no_longer_wants_hdr_puts_it_back() {
    let mut output = Fake::ten_bits();
    let done = apply(State::Hdr, Event::ModeChanged, None, &mut output);
    assert_eq!(
        done,
        Outcome {
            state: State::Sdr,
            notes: vec![]
        }
    );
    assert_eq!(output.calls, ["hdr false", "bpc None"]);
}

#[test]
fn unplugging_goes_back_to_sdr_without_touching_the_card() {
    let mut output = Fake::ten_bits();
    for state in [
        State::Hdr,
        State::Trying,
        State::Sdr,
        State::Refused(Why::TestFailed),
    ] {
        let done = apply(state, Event::Unplugged, None, &mut output);
        assert_eq!(
            done,
            Outcome {
                state: State::Sdr,
                notes: vec![]
            }
        );
    }
    assert!(output.calls.is_empty());
}

#[test]
fn an_output_that_leaves_in_hdr_or_being_tried_gives_both_back_in_order() {
    for state in [State::Hdr, State::Trying] {
        let mut output = Fake::ten_bits();
        assert!(leave(state, &mut output).is_empty());
        assert_eq!(output.calls, ["hdr false", "bpc None"], "{state:?}");
    }
}

#[test]
fn an_output_that_leaves_in_sdr_or_refused_is_not_touched() {
    let mut output = Fake::ten_bits();
    for state in [
        State::Sdr,
        State::Refused(Why::TestFailed),
        State::Refused(Why::ModesetFailed),
    ] {
        assert!(leave(state, &mut output).is_empty());
    }
    assert!(output.calls.is_empty());
}

#[test]
fn what_the_card_does_not_take_back_on_leaving_is_in_the_notes() {
    let mut output = Fake {
        refuse_undo: true,
        ..Fake::ten_bits()
    };
    let notes = leave(State::Hdr, &mut output);
    assert_eq!(notes.len(), 2);
    let said = |text: &str| notes.iter().any(|note| note.contains(text));
    assert!(said("the HDR colorspace was not given back"));
    assert!(said("max bpc was not given back"));
    assert_eq!(output.calls, ["hdr false", "bpc None"], "both are tried");
}
