use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend, buffer::Buffer};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::model::Snapshot;

pub(super) fn adapter(powered: bool, discovering: bool) -> Adapter {
    Adapter {
        path: "/org/bluez/hci0".into(),
        alias: "laptop".into(),
        address: "00:11:22:33:44:55".into(),
        powered,
        discovering,
        sharing: false,
        discoverable: false,
    }
}

pub(super) fn device(name: &str, paired: bool, connected: bool) -> Device {
    Device {
        path: format!("/org/bluez/hci0/dev_{name}"),
        address: "AA:BB:CC:DD:EE:FF".into(),
        alias: name.into(),
        paired,
        connected,
        trusted: false,
        rssi: None,
        battery: None,
        network: None,
    }
}

pub(super) fn panel_with(powered: bool, discovering: bool, devices: Vec<Device>) -> BluetoothPanel {
    let mut panel = BluetoothPanel::new();
    panel.status = Load::Ready(Snapshot {
        adapter: Some(adapter(powered, discovering)),
        devices,
    });
    panel
}

pub(super) fn render(panel: &mut BluetoothPanel, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    terminal.backend().buffer().clone()
}

fn rows(buffer: &Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect()
        })
        .collect()
}

pub(super) fn screen(panel: &mut BluetoothPanel, width: u16, height: u16) -> String {
    rows(&render(panel, width, height)).join("\n")
}

/// Where `needle` starts on the screen, as column and row.
pub(super) fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    for (y, row) in rows(buffer).iter().enumerate() {
        if let Some(byte) = row.find(needle) {
            let x = row[..byte].chars().count();
            return (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
        }
    }
    panic!("{needle:?} is not on the screen");
}

#[test]
fn before_there_is_anything_it_says_it_is_looking() {
    for status in [Load::Idle, Load::Loading] {
        let mut panel = BluetoothPanel::new();
        panel.status = status;
        assert!(screen(&mut panel, 60, 5).contains("Looking for Bluetooth"));
    }
}

#[test]
fn each_way_it_can_fail_is_said_in_its_own_words() {
    let mut panel = BluetoothPanel::new();
    panel.status = Load::Failed(Failure::Unavailable);
    assert!(screen(&mut panel, 80, 5).contains("service is not running"));
    panel.status = Load::Failed(Failure::Other("bus is down".into()));
    assert!(screen(&mut panel, 80, 5).contains("bus is down"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 80, 5).contains("No Bluetooth adapter"));
}

#[test]
fn the_adapter_is_named_with_its_address_and_whether_it_is_on() {
    let mut panel = panel_with(true, false, vec![]);
    let buffer = render(&mut panel, 80, 8);
    let text = rows(&buffer).join("\n");
    assert!(text.contains("laptop  00:11:22:33:44:55"));
    let (x, y) = find(&buffer, "On");
    assert_eq!(buffer[(x, y)].fg, palette::good());

    let mut off = panel_with(false, false, vec![]);
    let buffer = render(&mut off, 80, 8);
    let (x, y) = find(&buffer, "Off");
    assert_eq!(buffer[(x, y)].fg, palette::muted());
}

#[test]
fn the_columns_are_titled_in_order_above_the_devices() {
    let mut panel = panel_with(true, false, vec![device("A", true, false)]);
    let buffer = render(&mut panel, 100, 8);
    let (name, title_row) = find(&buffer, "Name");
    let mut at = name;
    for title in ["Address", "State", "Trusted", "Battery", "Signal"] {
        let (x, y) = find(&buffer, title);
        assert_eq!(y, title_row, "{title} is on the same line");
        assert!(x > at, "{title} comes after the one before");
        at = x;
    }
    assert_eq!(buffer[(name, title_row)].fg, palette::muted());
    assert!(find(&buffer, "A  ").1 > title_row, "the devices are below");
}

#[test]
fn scanning_and_working_are_shown_only_while_they_are_true() {
    let mut idle = panel_with(true, false, vec![]);
    let text = screen(&mut idle, 80, 8);
    assert!(!text.contains("Looking for devices") && !text.contains("Working"));

    let mut busy = panel_with(true, true, vec![]);
    busy.pending = 1;
    let text = screen(&mut busy, 80, 8);
    assert!(text.contains("Looking for devices") && text.contains("Working"));
}

#[test]
fn a_device_row_shows_its_state_trust_battery_and_signal() {
    let mut speaker = device("Speaker", true, true);
    speaker.trusted = true;
    speaker.battery = Some(80);
    speaker.rssi = Some(-52);
    let mut panel = panel_with(true, false, vec![speaker]);
    let text = screen(&mut panel, 100, 8);
    let row = text.lines().find(|l| l.contains("Speaker")).unwrap();
    for part in ["AA:BB:CC:DD:EE:FF", "Connected", "yes", "80%", "-52 dBm"] {
        assert!(row.contains(part), "{part:?} in {row:?}");
    }
}

#[test]
fn what_a_device_does_not_report_is_a_dash_and_the_state_follows_pairing() {
    let mut panel = panel_with(
        true,
        false,
        vec![
            device("Known", true, false),
            device("Stranger", false, false),
        ],
    );
    let text = screen(&mut panel, 100, 8);
    let known = text.lines().find(|l| l.contains("Known")).unwrap();
    let stranger = text.lines().find(|l| l.contains("Stranger")).unwrap();
    assert!(known.contains("Paired") && stranger.contains("Not paired"));
    assert!(known.contains("no") && known.matches('-').count() >= 2);
}

#[test]
fn the_names_are_colored_by_how_connected_they_are() {
    let mut panel = panel_with(
        true,
        false,
        vec![
            device("Live", true, true),
            device("Known", true, false),
            device("Stranger", false, false),
        ],
    );
    let buffer = render(&mut panel, 100, 8);
    let color = |name| {
        let (x, y) = find(&buffer, name);
        buffer[(x, y)].fg
    };
    assert_eq!(color("Live"), palette::good());
    assert_eq!(color("Known"), palette::text());
    assert_eq!(color("Stranger"), palette::muted());
}

#[test]
fn the_cursor_marks_one_row_and_follows_the_keys() {
    let mut panel = panel_with(
        true,
        false,
        vec![device("First", true, false), device("Second", true, false)],
    );
    let buffer = render(&mut panel, 100, 8);
    let (_, first) = find(&buffer, "First");
    let (marker, at) = find(&buffer, "\u{25b8}");
    assert_eq!(at, first);
    assert_eq!(buffer[(marker, at)].bg, palette::surface());
    let (x, second) = find(&buffer, "Second");
    assert_ne!(buffer[(x, second)].bg, palette::surface());

    panel.handle_key(KeyCode::Char('j'), Focus::Work);
    let buffer = render(&mut panel, 100, 8);
    let (_, now) = find(&buffer, "\u{25b8}");
    assert_eq!(now, find(&buffer, "Second").1);
}

#[test]
fn an_empty_list_says_what_to_do_depending_on_the_adapter() {
    let mut on = panel_with(true, false, vec![]);
    assert!(screen(&mut on, 80, 8).contains("Press s to look"));
    let mut off = panel_with(false, false, vec![]);
    let buffer = render(&mut off, 80, 8);
    assert!(rows(&buffer).join("\n").contains("Press p to turn it on"));
    let (x, y) = find(&buffer, "Bluetooth is off");
    assert_eq!(buffer[(x, y)].fg, palette::warn());
}

#[test]
fn a_failed_command_is_told_below_the_list_in_red() {
    let mut panel = panel_with(true, false, vec![device("A", true, false)]);
    panel.notice = Some("Page timeout".into());
    let buffer = render(&mut panel, 80, 8);
    let (x, y) = find(&buffer, "Page timeout");
    assert_eq!(y, 7, "the last line");
    assert_eq!(buffer[(x, y)].fg, palette::bad());
}

#[test]
fn forgetting_asks_by_name_and_the_question_comes_before_a_notice() {
    let mut panel = panel_with(true, false, vec![device("Speaker", true, false)]);
    panel.notice = Some("old news".into());
    panel.forgetting = Some("/org/bluez/hci0/dev_Speaker".into());
    let buffer = render(&mut panel, 80, 8);
    let (x, y) = find(&buffer, "Forget Speaker?");
    assert_eq!(buffer[(x, y)].fg, palette::warn());
    assert!(!rows(&buffer).join("\n").contains("old news"));
}

#[test]
fn a_long_name_is_cut_and_the_columns_stay_aligned() {
    let long = "x".repeat(60);
    let mut panel = panel_with(
        true,
        false,
        vec![device(&long, true, false), device("Short", true, false)],
    );
    let buffer = render(&mut panel, 100, 8);
    let text = rows(&buffer).join("\n");
    assert!(text.contains('\u{2026}'));
    assert!(!text.contains(&long));
    let (a, _) = find(&buffer, "AA:BB");
    let columns: Vec<_> = rows(&buffer)
        .iter()
        .filter_map(|r| r.find("AA:BB").map(|byte| r[..byte].chars().count()))
        .collect();
    assert!(columns.iter().all(|c| *c == usize::from(a)), "{columns:?}");
}

#[test]
fn the_cursor_stays_in_view_in_a_long_list() {
    let devices: Vec<_> = (0..30)
        .map(|n| device(&format!("dev{n:02}"), true, false))
        .collect();
    let mut panel = panel_with(true, false, devices);
    for _ in 0..25 {
        panel.handle_key(KeyCode::Char('j'), Focus::Work);
    }
    let text = screen(&mut panel, 100, 10);
    assert!(text.contains("dev25"), "{text}");
    assert!(!text.contains("dev00"));
}

#[test]
fn a_tiny_area_never_panics() {
    for (width, height) in [(1, 1), (5, 1), (10, 3), (4, 4), (80, 2)] {
        let mut panel = panel_with(true, true, vec![device("A", true, true)]);
        panel.notice = Some("x".into());
        render(&mut panel, width, height);
    }
}

#[test]
fn fit_pads_what_is_short_and_cuts_what_is_long_with_an_ellipsis() {
    assert_eq!(fit("ab", 5), "ab   ");
    assert_eq!(fit("abcde", 5), "abc\u{2026} ");
    assert_eq!(fit("abcdefgh", 5), "abc\u{2026} ");
    assert_eq!(fit("", 3), "   ");
    assert_eq!(fit("abcd", 5).chars().count(), 5);
    assert_eq!(fit("abcdefgh", 5).chars().count(), 5);
}
