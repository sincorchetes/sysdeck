use super::*;

fn ids(root: &MenuEntry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
}

fn vpns() -> View {
    View {
        vpns: vec![
            Entry::for_test("work", true, false),
            Entry::for_test("home", false, false),
            Entry::for_test("coming", true, true),
        ],
    }
}

#[test]
fn each_vpn_is_an_entry_marked_when_up_and_the_settings_come_last() {
    let (root, pins) = build(&vpns());
    assert_eq!(ids(&root), [100, 101, 102, 0, OPEN_SETTINGS]);
    assert_eq!(root.children[0].toggle, Some(Toggle::Check(true)));
    assert_eq!(root.children[1].toggle, Some(Toggle::Check(false)));
    assert!(matches!(pins, Pins::Vpns(seen) if seen.len() == 3));
}

#[test]
fn one_that_is_changing_is_left_alone_until_it_settles() {
    let (root, _) = build(&vpns());
    assert!(root.children[0].enabled && root.children[1].enabled);
    assert!(!root.children[2].enabled);
}

#[test]
fn a_name_that_is_not_ours_is_cut_and_has_no_control_characters() {
    let long = "w".repeat(200) + "\u{1b}[2J";
    let view = View {
        vpns: vec![Entry::for_test(&long, false, false)],
    };
    let label = &build(&view).0.children[0].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() <= 48);
}

#[test]
fn an_id_that_is_no_vpn_seen_does_nothing() {
    let pins = Pins::Vpns(vec![]);
    assert!(!click(100, &pins), "past the ones seen");
    assert!(!click(0, &pins));
    assert!(!click(-1, &pins));
    assert!(!click(i32::MAX, &pins));
    assert!(!click(100, &Pins::None), "no VPNs were pinned");
}
