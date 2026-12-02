use super::*;

const KIB: f64 = 1024.0;
const MIB: u64 = 1024 * 1024;

fn interface(
    name: &str,
    rx: u64,
    tx: u64,
    rx_rate: Option<f64>,
    tx_rate: Option<f64>,
) -> InterfaceUsage {
    InterfaceUsage {
        name: name.into(),
        rx_bytes: rx,
        tx_bytes: tx,
        rx_rate,
        tx_rate,
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn a_machine_with_no_interfaces_has_no_line() {
    assert_eq!(line(&[]), None);
}

#[test]
fn the_loopback_and_interfaces_that_never_moved_a_byte_are_not_the_network() {
    let interfaces = [
        interface("lo", 5 * MIB, 5 * MIB, Some(9.0 * KIB), Some(9.0 * KIB)),
        interface("docker0", 0, 0, Some(0.0), Some(0.0)),
    ];

    assert_eq!(line(&interfaces), None);
}

#[test]
fn an_interface_shows_how_fast_it_receives_and_sends_and_the_totals_follow() {
    let interfaces = [interface(
        "wlp2s0",
        3 * MIB,
        MIB,
        Some(1.5 * KIB),
        Some(512.0),
    )];

    let line = line(&interfaces).unwrap();

    assert_eq!(
        text(&line),
        "Network  wlp2s0 ↓ 1.5 KiB/s ↑ 512 B/s   since boot ↓ 3.0 MiB ↑ 1.0 MiB"
    );
}

#[test]
fn before_there_is_a_rate_the_line_still_shows_the_interface_and_dashes() {
    let interfaces = [interface("eth0", 100, 200, None, None)];

    let text = text(&line(&interfaces).unwrap());

    assert!(text.contains("eth0 ↓ - ↑ -"), "{text}");
}

#[test]
fn the_busiest_interface_goes_first_and_only_three_are_shown() {
    let interfaces = [
        interface("slow", 10, 10, Some(1.0), Some(0.0)),
        interface("fast", 10, 10, Some(9.0 * KIB), Some(0.0)),
        interface("medium", 10, 10, Some(4.0 * KIB), Some(0.0)),
        interface("slowest", 10, 10, Some(0.5), Some(0.0)),
    ];

    let text = text(&line(&interfaces).unwrap());

    let at = |name: &str| text.find(name).unwrap_or(usize::MAX);
    assert!(
        at("fast") < at("medium") && at("medium") < at("slow "),
        "{text}"
    );
    assert!(!text.contains("slowest"), "only three: {text}");
}

#[test]
fn what_no_interface_moves_now_is_ordered_by_what_it_has_moved_in_all() {
    let interfaces = [
        interface("small", MIB, 0, Some(0.0), Some(0.0)),
        interface("big", 900 * MIB, 0, Some(0.0), Some(0.0)),
    ];

    let text = text(&line(&interfaces).unwrap());

    assert!(
        text.find("big").unwrap() < text.find("small").unwrap(),
        "{text}"
    );
}

#[test]
fn the_totals_add_up_every_interface_that_moved_something_not_only_those_shown() {
    let interfaces = [
        interface("a", MIB, MIB, Some(4.0), Some(0.0)),
        interface("b", MIB, MIB, Some(3.0), Some(0.0)),
        interface("c", MIB, MIB, Some(2.0), Some(0.0)),
        interface("d", MIB, MIB, Some(1.0), Some(0.0)),
        interface("lo", 100 * MIB, 100 * MIB, None, None),
    ];

    let text = text(&line(&interfaces).unwrap());

    assert!(text.ends_with("since boot ↓ 4.0 MiB ↑ 4.0 MiB"), "{text}");
}

#[test]
fn the_names_are_in_the_accent_color_and_the_totals_are_muted() {
    let line = line(&[interface("eth0", 1, 1, Some(0.0), Some(0.0))]).unwrap();

    let name = line.spans.iter().find(|s| s.content == "eth0").unwrap();
    assert_eq!(name.style.fg, Some(palette::accent()));
    assert_eq!(line.spans.last().unwrap().style.fg, Some(palette::muted()));
}

#[test]
fn the_words_come_in_spanish_too() {
    assert_eq!(t!("net_meter.title", locale = "es-ES"), "Red");
    assert_eq!(
        t!("net_meter.since_boot", locale = "es-ES"),
        "desde el arranque"
    );
}
