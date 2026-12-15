use sysdeck_power::indicator::Choice;

use super::*;

fn daemon(name: &str, on: bool) -> Choice<String> {
    Choice {
        what: name.to_owned(),
        on,
        enabled: true,
        pin: Pin::Daemon {
            name: name.to_owned(),
            on,
        },
    }
}

fn system(profile: SystemProfile, on: bool, enabled: bool) -> Choice<SystemProfile> {
    Choice {
        what: profile,
        on,
        enabled,
        pin: Pin::System { profile, on },
    }
}

fn view() -> View {
    View {
        active: "balanced".to_owned(),
        system_active: Some(SystemProfile::Balanced),
        degraded: false,
        profiles: vec![
            daemon("performance", false),
            daemon("balanced", true),
            daemon("gaming\u{1b}[2J", false),
        ],
        system: vec![
            system(SystemProfile::FullPerformance, false, false),
            system(SystemProfile::Balanced, true, true),
        ],
        savings: vec![],
        charge: vec![],
    }
}

fn chosen(root: &Entry) -> Vec<(&str, bool, bool)> {
    root.children
        .iter()
        .filter(|entry| entry.id >= FIRST_CHOICE)
        .map(|entry| {
            let on = match entry.toggle {
                Some(Toggle::Radio(on) | Toggle::Check(on)) => on,
                None => panic!("every choice is marked: {}", entry.label),
            };
            (entry.label.as_str(), on, entry.enabled)
        })
        .collect()
}

#[test]
fn the_two_kinds_of_profile_are_two_groups_of_one_list_with_the_one_in_use_marked() {
    let (root, pins) = build(&view());
    assert_eq!(
        chosen(&root),
        [
            ("Performance", false, true),
            ("Balanced", true, true),
            ("gaming[2J", false, true),
            ("Full performance", false, false),
            ("Balanced", true, true),
        ]
    );
    assert!(matches!(&pins, Pins::Power(seen) if seen.len() == 5));
}

#[test]
fn the_groups_have_a_title_that_cannot_be_chosen_and_nothing_is_empty() {
    let (root, _) = build(&view());
    let titles: Vec<_> = root
        .children
        .iter()
        .filter(|entry| entry.id == 0 && entry.enabled == false && !entry.label.is_empty())
        .map(|entry| entry.label.as_str())
        .collect();
    assert_eq!(titles, ["Power profile", "System profile"]);
    let mut bare = view();
    bare.system.clear();
    let (root, _) = build(&bare);
    assert!(
        root.children
            .iter()
            .all(|entry| entry.label != "System profile")
    );
}

#[test]
fn the_id_of_a_choice_stands_for_the_pin_in_its_place_and_no_other_one() {
    let (_, pins) = build(&view());
    let Pins::Power(seen) = &pins else {
        panic!("power pins");
    };
    assert_eq!(
        seen[1],
        Pin::Daemon {
            name: "balanced".to_owned(),
            on: true
        }
    );
    assert!(!click(FIRST_CHOICE - 1, &pins), "before the first");
    assert!(!click(FIRST_CHOICE + 5, &pins), "after the last");
    assert!(!click(-1, &pins));
    assert!(!click(FIRST_CHOICE, &Pins::None), "pins of another menu");
}
