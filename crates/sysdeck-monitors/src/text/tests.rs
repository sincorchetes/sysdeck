use super::*;

const HD: Mode = Mode {
    width: 1920,
    height: 1080,
    refresh: 60_000,
};
const SMALL: Mode = Mode {
    width: 1280,
    height: 720,
    refresh: 50_000,
};

#[test]
fn what_is_written_is_read_back() {
    let entries = vec![
        Entry {
            name: "HDMI-A-1".into(),
            wish: Wish {
                on: true,
                mode: Some(SMALL),
                side: Some(Side::Left),
                scale: Some(150),
            },
            now: Some(HD),
            now_scale: Some(125),
            modes: vec![HD, SMALL],
        },
        Entry::wanted(
            "eDP-1",
            Wish {
                on: false,
                ..Wish::default()
            },
        ),
    ];
    assert_eq!(parse(&render(&entries)), entries);
}

#[test]
fn what_makes_no_sense_is_left_out_with_its_modes() {
    let text = "\
mode 1920x1080@60000
monitor ../x on
mode 1920x1080@60000
monitor A maybe
monitor B on mode=0x1@1
monitor C on side=behind
monitor D on colour=red
monitor E on loose
monitor
other F on
monitor G on
mode 1920x0@1
mode nonsense
mode 1920x1080@60000
";
    let found = parse(text);
    assert_eq!(
        found.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
        ["G"]
    );
    assert_eq!(found.first().map(|e| e.modes.clone()), Some(vec![HD]));
}

#[test]
fn the_modes_of_a_monitor_left_out_are_not_given_to_the_one_before() {
    let found = parse("monitor G on\nmonitor bad maybe\nmode 1920x1080@60000\n");
    assert_eq!(found.first().map(|e| e.modes.len()), Some(0));
    for zero in ["0x1@1", "1x0@1", "1x1@0"] {
        assert_eq!(read_mode(zero), None, "{zero}");
    }
}

#[test]
fn a_scale_outside_what_is_offered_is_not_taken() {
    for scale in ["99", "301", "0", "x"] {
        assert!(parse(&format!("monitor A on scale={scale}")).is_empty());
    }
    assert_eq!(
        parse("monitor A on scale=100\nmonitor B on scale=300").len(),
        2
    );
}

#[test]
fn counts_and_names_are_bounded() {
    let many = "monitor A on\n".repeat(MAX_MONITORS + 5);
    assert_eq!(parse(&many).len(), MAX_MONITORS);
    let modes = format!("monitor A on\n{}", "mode 1x1@1\n".repeat(MAX_MODES + 5));
    assert_eq!(
        parse(&modes).first().map(|e| e.modes.len()),
        Some(MAX_MODES)
    );
    let long = "a".repeat(MAX_NAME + 1);
    assert!(parse(&format!("monitor {long} on")).is_empty());
    assert_eq!(
        parse(&format!("monitor {} on", "a".repeat(MAX_NAME))).len(),
        1
    );
    // A name that could say something else is never written.
    let sneaky = Entry::wanted("A on\nmonitor B", Wish::default());
    assert!(parse(&render(&[sneaky])).is_empty());
}
