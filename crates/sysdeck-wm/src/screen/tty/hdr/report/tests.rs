#![allow(clippy::unwrap_used)]

use sysdeck_monitors::hdr::{Report, read};

use super::*;

/// A folder of this test only, taken away when it ends, also if it ends by failing.
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("sysdeck-hdr-report-{}", std::process::id())))
    }

    fn folders(&self) -> Folders {
        Folders {
            config: self.0.join("config"),
            session: self.0.join("session"),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_state_is_told_as_what_it_is() {
    assert_eq!(status_of(State::Sdr), Status::Sdr);
    assert_eq!(status_of(State::Trying), Status::Sdr);
    assert_eq!(status_of(State::Hdr), Status::Hdr);
    assert_eq!(
        status_of(State::Refused(Why::TestFailed)),
        Status::Refused(Reason::Test)
    );
    assert_eq!(
        status_of(State::Refused(Why::ModesetFailed)),
        Status::Refused(Reason::Modeset)
    );
}

#[test]
fn the_monitors_keep_their_names_and_their_order() {
    let told = monitors_of([
        ("HDMI-A-1".to_owned(), State::Hdr),
        ("eDP-1".to_owned(), State::Sdr),
    ]);
    assert_eq!(
        told,
        [
            Monitor {
                name: "HDMI-A-1".into(),
                status: Status::Hdr
            },
            Monitor {
                name: "eDP-1".into(),
                status: Status::Sdr
            },
        ]
    );
    assert!(monitors_of([]).is_empty());
}

#[test]
fn asked_for_the_file_says_it_and_not_asked_for_there_is_no_file() {
    let scratch = Scratch::new();
    let folders = scratch.folders();
    let told = monitors_of([("HDMI-A-1".to_owned(), State::Hdr)]);
    tell(&folders, Mode::Off, &told).unwrap();
    assert_eq!(read(&folders), Report::NotAsked);
    tell(&folders, Mode::On, &told).unwrap();
    assert_eq!(read(&folders), Report::Monitors(told));
}
