use super::*;

fn view(powered: bool, searching: bool, discoverable: bool, devices: Vec<Dev>) -> View {
    View {
        powered,
        searching,
        discoverable,
        devices,
    }
}

fn ids(root: &Entry) -> Vec<i32> {
    root.children.iter().map(|e| e.id).collect()
}

fn devices() -> Vec<Dev> {
    vec![
        Dev::for_test("buds", true, true, Some(80)),
        Dev::for_test("speaker", true, false, None),
        Dev::for_test("phone", false, false, None),
    ]
}

#[test]
fn with_the_adapter_on_the_menu_lists_the_devices_and_what_can_be_done() {
    let (root, pins) = build(&view(true, false, false, devices()));
    assert_eq!(
        ids(&root),
        [
            POWER_OFF,
            0,
            100,
            101,
            102,
            0,
            SEARCH_ON,
            FOUND_ON,
            0,
            OPEN_SETTINGS
        ]
    );
    assert!(matches!(pins, Pins::Devices(seen) if seen.len() == 3));
}

#[test]
fn what_is_going_on_is_offered_to_be_stopped() {
    let (root, _) = build(&view(true, true, true, vec![]));
    let all = ids(&root);
    assert!(all.contains(&SEARCH_OFF) && all.contains(&FOUND_OFF));
    assert!(!all.contains(&SEARCH_ON) && !all.contains(&FOUND_ON));
}

#[test]
fn a_device_shows_its_battery_whether_it_is_connected_and_when_it_is_to_pair() {
    let (root, _) = build(&view(true, false, false, devices()));
    let by_name = |name: &str| root.children.iter().find(|e| e.label.starts_with(name));
    let buds = by_name("buds").unwrap();
    assert!(buds.label.contains("80%"), "{}", buds.label);
    assert_eq!(buds.toggle, Some(Toggle::Check(true)));
    assert_eq!(
        by_name("speaker").unwrap().toggle,
        Some(Toggle::Check(false))
    );
    let phone = by_name("phone").unwrap();
    assert!(phone.label.contains("pair"), "{}", phone.label);
    assert!(phone.enabled, "choosing it opens the window");
}

#[test]
fn with_the_adapter_off_the_menu_only_offers_to_turn_it_on() {
    let (root, pins) = build(&view(false, false, false, devices()));
    assert_eq!(ids(&root), [POWER_ON, 0, OPEN_SETTINGS]);
    assert_eq!(pins, Pins::Devices(vec![]));
}

#[test]
fn with_no_devices_it_says_so_but_still_offers_to_look() {
    let (root, _) = build(&view(true, false, false, vec![]));
    assert!(!root.children[2].enabled);
    assert!(ids(&root).contains(&SEARCH_ON));
}

#[test]
fn a_name_that_is_not_ours_is_cut_and_has_no_control_characters() {
    let long = "w".repeat(200) + "\u{1b}[2J";
    let nearby = vec![Dev::for_test(&long, true, false, None)];
    let (root, _) = build(&view(true, false, false, nearby));
    let label = &root.children[2].label;
    assert!(!label.contains('\u{1b}'));
    assert!(label.chars().count() <= 48);
}

#[test]
fn an_id_that_is_no_device_seen_does_nothing() {
    let pins = Pins::Devices(vec![]);
    assert!(!click(100, &pins), "past the ones seen");
    assert!(!click(0, &pins));
    assert!(!click(-1, &pins));
    assert!(!click(i32::MAX, &pins));
    assert!(!click(100, &Pins::None), "no devices were pinned");
}
