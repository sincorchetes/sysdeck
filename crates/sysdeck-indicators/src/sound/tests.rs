use super::*;

fn output(percent: u32, muted: bool) -> Option<Output> {
    Some(Output { percent, muted })
}

#[test]
fn a_muted_output_is_muted_whatever_its_level_and_no_output_is_nothing() {
    assert_eq!(state_of(output(80, true)), Some(State::Sound(Sound::Muted)));
    assert_eq!(
        state_of(output(80, false)),
        Some(State::Sound(Sound::Level(80)))
    );
    assert_eq!(state_of(None), None);
}

#[test]
fn a_level_that_does_not_fit_is_the_largest_one() {
    assert_eq!(
        state_of(output(100_000, false)),
        Some(State::Sound(Sound::Level(u8::MAX)))
    );
}
