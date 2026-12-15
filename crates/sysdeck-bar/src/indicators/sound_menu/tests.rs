use sysdeck_audio::default_output::{
    Output,
    menu::{Choice, View},
    noise::Noise,
};

use sysdeck_tray::Kind;

use super::*;

fn view(input: Option<Output>, muted: bool) -> View {
    View {
        output: Output { percent: 60, muted },
        input,
        outputs: vec![
            Choice {
                id: "speakers".into(),
                label: "Speakers".into(),
                default: true,
            },
            Choice {
                id: "hdmi".into(),
                label: "HDMI".into(),
                default: false,
            },
        ],
        noise: None,
    }
}

fn labels(root: &Entry) -> Vec<&str> {
    root.children.iter().map(|e| e.label.as_str()).collect()
}

#[test]
fn the_level_is_a_bar_of_blocks_and_a_percent() {
    assert_eq!(level_bar(0, false), "▕░░░░░░░░░░▏ 0%");
    assert_eq!(level_bar(60, false), "▕██████░░░░▏ 60%");
    assert_eq!(level_bar(100, false), "▕██████████▏ 100%");
    assert!(
        level_bar(80, true).ends_with("80% (muted)"),
        "{}",
        level_bar(80, true)
    );
}

#[test]
fn a_level_over_a_hundred_fills_the_bar_and_says_the_percent() {
    assert_eq!(level_bar(130, false), "▕██████████▏ 130%");
}

#[test]
fn the_menu_has_the_level_the_mute_and_the_outputs_with_the_one_in_use_marked() {
    let (root, pins) = build(&view(None, false));
    let ids: Vec<i32> = root.children.iter().map(|e| e.id).collect();
    assert_eq!(ids, [LEVEL, MUTE_OUTPUT, 0, 100, 101, 0, OPEN_SETTINGS]);
    assert_eq!(root.children[2].kind, Kind::Separator);
    assert_eq!(root.children[3].toggle, Some(Toggle::Radio(true)));
    assert_eq!(root.children[4].toggle, Some(Toggle::Radio(false)));
    assert_eq!(pins, ["speakers", "hdmi"]);
}

#[test]
fn a_muted_output_offers_to_unmute_and_a_microphone_is_listed_only_when_there_is_one() {
    let (root, _) = build(&view(None, true));
    assert_eq!(root.children[1].id, UNMUTE_OUTPUT);
    let mic = Some(Output {
        percent: 100,
        muted: false,
    });
    let (root, _) = build(&view(mic, false));
    assert_eq!(root.children[2].id, MUTE_MICROPHONE);
    let muted = Some(Output {
        percent: 100,
        muted: true,
    });
    let (root, _) = build(&view(muted, false));
    assert_eq!(root.children[2].id, UNMUTE_MICROPHONE);
    assert_eq!(labels(&root).len(), 8);
}

#[test]
fn an_entry_asks_for_what_it_says_and_an_output_is_found_by_what_was_read() {
    let pins = vec!["speakers".to_owned(), "hdmi".to_owned()];
    assert_eq!(
        change_of(MUTE_OUTPUT, &pins),
        Some(Change::Mute {
            output: true,
            muted: true
        })
    );
    assert_eq!(
        change_of(UNMUTE_OUTPUT, &pins),
        Some(Change::Mute {
            output: true,
            muted: false
        })
    );
    assert_eq!(
        change_of(MUTE_MICROPHONE, &pins),
        Some(Change::Mute {
            output: false,
            muted: true
        })
    );
    assert_eq!(
        change_of(UNMUTE_MICROPHONE, &pins),
        Some(Change::Mute {
            output: false,
            muted: false
        })
    );
    assert_eq!(
        change_of(101, &pins),
        Some(Change::Default {
            id: "hdmi".to_owned()
        })
    );
}

#[test]
fn what_is_not_an_entry_asks_for_nothing() {
    let pins = vec!["speakers".to_owned()];
    assert_eq!(change_of(102, &pins), None, "past the outputs read");
    assert_eq!(change_of(LEVEL, &pins), None);
    assert_eq!(change_of(0, &pins), None);
    assert_eq!(change_of(-5, &pins), None);
    assert_eq!(change_of(i32::MAX, &pins), None);
}

#[test]
fn at_most_a_dozen_outputs_are_listed_and_a_long_name_is_cut() {
    let mut many = view(None, false);
    many.outputs = (0..40)
        .map(|n| Choice {
            id: format!("out-{n}"),
            label: "x".repeat(200) + "\u{1b}[2J",
            default: n == 0,
        })
        .collect();
    let (root, pins) = build(&many);
    assert_eq!(pins.len(), 12);
    let outputs = &root.children[3..15];
    assert_eq!(outputs.len(), 12);
    assert!(outputs.iter().all(|e| e.label.chars().count() <= 48));
    assert!(outputs.iter().all(|e| !e.label.contains('\u{1b}')));
}

fn with_noise(reduced: bool) -> View {
    View {
        noise: Some(Noise {
            reduced,
            switch_to: "rnnoise_source".into(),
        }),
        ..view(
            Some(Output {
                percent: 100,
                muted: false,
            }),
            false,
        )
    }
}

#[test]
fn noise_reduction_is_offered_only_when_the_system_has_a_filter_and_says_what_it_would_do() {
    let (root, _) = build(&view(None, false));
    assert!(!root.children.iter().any(|e| (150..200).contains(&e.id)));
    let (on, _) = build(&with_noise(false));
    let (off, _) = build(&with_noise(true));
    let entry_of = |root: &Entry| {
        root.children
            .iter()
            .find(|e| (150..200).contains(&e.id))
            .cloned()
    };
    let (on, off) = (entry_of(&on).unwrap(), entry_of(&off).unwrap());
    assert_ne!(on.label, off.label);
    assert!(on.label.starts_with("Reduce") && off.label.starts_with("Stop"));
}

#[test]
fn the_filter_is_pinned_after_the_outputs_and_found_by_that() {
    let (root, pins) = build(&with_noise(false));
    assert_eq!(pins, ["speakers", "hdmi", "rnnoise_source"]);
    let id = root
        .children
        .iter()
        .map(|e| e.id)
        .find(|id| (150..200).contains(id))
        .unwrap();
    assert_eq!(id, 152);
    assert_eq!(
        change_of(id, &pins),
        Some(Change::Input {
            id: "rnnoise_source".to_owned()
        })
    );
    assert_eq!(change_of(153, &pins), None, "past the pins");
}
