use sysdeck_monitors::Side;

use super::*;
use sysdeck_monitors::write;

use crate::screens::testing::TempDir;

const HD: sysdeck_monitors::Mode = sysdeck_monitors::Mode {
    width: 1920,
    height: 1080,
    refresh: 60_000,
};

fn desktop(home: &TempDir) -> (SysdeckWm, Folders) {
    let folders = Folders {
        config: home.path().join("config"),
        session: home.path().join("session"),
    };
    (SysdeckWm::at(folders.clone()), folders)
}

fn on_the_left() -> Settings {
    Settings {
        on: true,
        size: Some((1920, 1080)),
        rate: Some(60_000),
        scale: Some(1.25),
        side: Some(Side::Left),
        rotation: None,
    }
}

#[test]
fn the_monitors_are_those_the_compositor_says() {
    let home = TempDir::new();
    let (wm, folders) = desktop(&home);
    assert_eq!(wm.screens(), Ok(vec![]));
    let seen = Entry {
        name: "eDP-1".into(),
        wish: Wish {
            on: true,
            size: None,
            rate: None,
            side: Some(Side::Above),
            rotation: None,
            scale: None,
        },
        now: Some(HD),
        now_scale: Some(150),
        modes: vec![HD],
    };
    let tv = Entry::wanted("HDMI-A-1", Wish::default());
    write(&folders.seen(), &[seen, tv]).unwrap();

    let screens = wm.screens().unwrap();
    let labels: Vec<_> = screens.iter().map(|s| s.label.clone()).collect();
    assert_eq!(labels, [t!("built_in"), t!("external")]);
    let first = screens.first().unwrap();
    assert_eq!(first.current, Some(mode(HD)));
    assert_eq!(first.modes, [mode(HD)]);
    assert_eq!((first.now.size, first.now.side), (None, Some(Side::Above)));
    assert_eq!((first.now.scale, first.current_scale), (None, Some(1.5)));
}

#[test]
fn a_change_is_on_trial_until_it_is_kept() {
    let home = TempDir::new();
    let (wm, folders) = desktop(&home);
    let wanted = Entry::wanted(
        "HDMI-A-1",
        Wish {
            on: true,
            size: Some((1920, 1080)),
            rate: Some(60_000),
            side: Some(Side::Left),
            rotation: None,
            scale: Some(125),
        },
    );

    wm.apply("HDMI-A-1", &on_the_left()).unwrap();
    assert_eq!(
        read(&folders.trial()).unwrap(),
        std::slice::from_ref(&wanted)
    );
    assert!(!folders.saved().exists());

    let other = Entry::wanted("DP-1", Wish::default());
    write(&folders.saved(), std::slice::from_ref(&other)).unwrap();
    wm.keep("HDMI-A-1", &on_the_left()).unwrap();
    assert_eq!(read(&folders.saved()).unwrap(), [other, wanted]);
    assert!(!folders.trial().exists());
    // With no trial left there is nothing to forget.
    assert_eq!(wm.keep("HDMI-A-1", &on_the_left()), Ok(()));
    // One that cannot be forgotten is said.
    fs::create_dir_all(folders.trial()).unwrap();
    assert!(wm.keep("HDMI-A-1", &on_the_left()).is_err());
}

#[test]
fn a_kept_change_and_a_shortcut_of_the_compositor_at_once_both_stay_in_the_file() {
    let home = TempDir::new();
    let (wm, folders) = desktop(&home);
    let saved = folders.saved();
    // The compositor changes the size of its own screen with a key while the panel keeps another.
    let key = {
        let saved = saved.clone();
        std::thread::spawn(move || {
            for n in 0..6 {
                let name = format!("DP-{n}");
                sysdeck_monitors::update(&saved, |entries| {
                    with(entries, Entry::wanted(&name, Wish::default()))
                })
                .unwrap();
            }
        })
    };
    for _ in 0..20 {
        wm.keep("HDMI-A-1", &on_the_left()).unwrap();
    }
    key.join().unwrap();
    let names: Vec<_> = read(&saved).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names.len(), 7, "{names:?}");
    assert!(names.contains(&"HDMI-A-1".to_owned()));
}

#[test]
fn the_hdr_of_a_monitor_comes_from_the_file_of_the_compositor_and_only_if_it_was_asked_for() {
    use sysdeck_monitors::hdr::{self, Monitor, Reason, Status};

    let home = TempDir::new();
    let (wm, folders) = desktop(&home);
    write(
        &folders.seen(),
        &[
            Entry::wanted("HDMI-A-1", Wish::default()),
            Entry::wanted("eDP-1", Wish::default()),
            Entry::wanted("DP-2", Wish::default()),
        ],
    )
    .unwrap();
    // Not asked for: no file, so no monitor says anything.
    let screens = wm.screens().unwrap();
    assert!(screens.iter().all(|screen| screen.hdr.is_none()));
    let told = [
        Monitor {
            name: "HDMI-A-1".into(),
            status: Status::Hdr,
        },
        Monitor {
            name: "eDP-1".into(),
            status: Status::Sdr,
        },
    ];
    hdr::set(&folders, &told).unwrap();
    let hdr_of = |name: &str| {
        wm.screens()
            .unwrap()
            .into_iter()
            .find(|screen| screen.name == name)
            .map(|screen| screen.hdr)
    };
    assert_eq!(hdr_of("HDMI-A-1"), Some(Some(Status::Hdr)));
    assert_eq!(hdr_of("eDP-1"), Some(Some(Status::Sdr)));
    // A monitor the file does not mention is not said to be anything.
    assert_eq!(hdr_of("DP-2"), Some(None));
    hdr::set(
        &folders,
        &[Monitor {
            name: "DP-2".into(),
            status: Status::Refused(Reason::Test),
        }],
    )
    .unwrap();
    assert_eq!(hdr_of("DP-2"), Some(Some(Status::Refused(Reason::Test))));
    // A file that is not what the compositor writes says nothing and breaks nothing.
    std::fs::write(folders.hdr(), [0xff, 0xfe]).unwrap();
    assert!(
        wm.screens()
            .unwrap()
            .iter()
            .all(|screen| screen.hdr.is_none())
    );
}
