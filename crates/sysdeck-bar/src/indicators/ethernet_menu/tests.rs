use super::*;

fn ids(root: &Entry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
}

fn wires() -> View {
    View {
        wires: vec![
            Wire::for_test("eth0", true, true, Some("192.168.1.5/24")),
            Wire::for_test("eth1", false, true, None),
            Wire::for_test("eth2", false, false, None),
        ],
    }
}

#[test]
fn each_wire_is_an_entry_and_the_settings_come_last() {
    let (root, pins) = build(&wires());
    assert_eq!(ids(&root), [100, 101, 102, 0, OPEN_SETTINGS]);
    assert!(matches!(pins, Pins::Wires(seen) if seen.len() == 3));
}

#[test]
fn a_connected_wire_is_marked_and_shows_its_address() {
    let (root, _) = build(&wires());
    let eth0 = &root.children[0];
    assert_eq!(eth0.toggle, Some(Toggle::Check(true)));
    assert!(eth0.label.contains("192.168.1.5/24"), "{}", eth0.label);
    assert_eq!(root.children[1].toggle, Some(Toggle::Check(false)));
}

#[test]
fn a_wire_with_no_cable_says_so_and_cannot_be_connected() {
    let (root, _) = build(&wires());
    let eth2 = &root.children[2];
    assert!(eth2.label.contains("no cable"), "{}", eth2.label);
    assert!(!eth2.enabled);
    assert!(root.children[0].enabled && root.children[1].enabled);
}

#[test]
fn a_connected_wire_can_be_taken_down_even_if_the_cable_is_gone() {
    let view = View {
        wires: vec![Wire::for_test("eth0", true, false, None)],
    };
    assert!(build(&view).0.children[0].enabled);
}

#[test]
fn a_name_that_is_not_ours_is_cut_and_has_no_control_characters() {
    let long = "w".repeat(200) + "\u{1b}[2J";
    let view = View {
        wires: vec![Wire::for_test(&long, false, true, None)],
    };
    let label = &build(&view).0.children[0].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() <= 48);
}

#[test]
fn an_id_that_is_no_wire_seen_does_nothing() {
    let pins = Pins::Wires(vec![]);
    assert!(!click(100, &pins), "past the ones seen");
    assert!(!click(0, &pins));
    assert!(!click(-1, &pins));
    assert!(!click(i32::MAX, &pins));
    assert!(!click(100, &Pins::None), "no wires were pinned");
}
