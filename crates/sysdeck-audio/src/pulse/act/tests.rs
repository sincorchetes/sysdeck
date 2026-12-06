use super::*;
use crate::model::NORM;

#[test]
fn a_volume_goes_to_the_thing_it_was_asked_for() {
    let raw = vec![NORM / 2, NORM / 2];
    for (target, wanted) in [
        (Target::Output(3), "SetSinkVolume"),
        (Target::Input(4), "SetSourceVolume"),
        (Target::Stream(5), "SetSinkInputVolume"),
    ] {
        let command = command(&Action::Volume {
            target,
            raw: raw.clone(),
        })
        .unwrap();
        assert!(format!("{command:?}").starts_with(wanted), "{command:?}");
    }
}

#[test]
fn a_volume_that_cannot_be_sent_is_refused_before_anything_is() {
    for raw in [vec![], vec![NORM * 2], vec![0; MAX_CHANNELS + 1]] {
        let result = command(&Action::Volume {
            target: Target::Output(1),
            raw,
        });
        assert!(matches!(result, Err(Trouble::Other(_))));
    }
}

#[test]
fn a_name_that_is_not_plain_is_refused() {
    for bad in ["", "a\0b", "a\nb"] {
        let result = command(&Action::Default {
            output: true,
            id: bad.into(),
        });
        assert!(result.is_err(), "{bad:?}");
    }
    assert!(
        command(&Action::Profile {
            card: 1,
            profile: "bad\nname".into()
        })
        .is_err()
    );
}

#[test]
fn mute_and_default_and_profile_become_their_commands() {
    let mute = command(&Action::Mute {
        target: Target::Stream(9),
        muted: true,
    })
    .unwrap();
    assert!(format!("{mute:?}").starts_with("SetSinkInputMute"));
    let default = command(&Action::Default {
        output: false,
        id: "alsa_input.x".into(),
    })
    .unwrap();
    assert!(format!("{default:?}").starts_with("SetDefaultSource"));
    let profile = command(&Action::Profile {
        card: 2,
        profile: "a2dp-sink".into(),
    })
    .unwrap();
    assert!(format!("{profile:?}").starts_with("SetCardProfile"));
}
