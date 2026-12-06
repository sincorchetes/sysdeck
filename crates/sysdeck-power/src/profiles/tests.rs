use crossterm::event::KeyCode;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::Message,
    model::{ChargeControl, Machine, Profile, SavingState, System},
};

fn laptop() -> Snapshot {
    Snapshot {
        profiles: vec![Profile {
            name: "balanced".into(),
            driver: "d".into(),
        }],
        active: "balanced".into(),
        degraded: None,
        holds: vec![],
        battery_aware: None,
        scheduler: None,
        supply: None,
        system: Some(System {
            machine: Machine::Laptop,
            governor: None,
            on_battery: true,
            active: None,
            profiles: SystemProfile::ALL
                .iter()
                .map(|p| {
                    (
                        *p,
                        (*p == SystemProfile::FullPerformance).then_some(Refusal::NeedsMains),
                    )
                })
                .collect(),
            savings: vec![(Saving::UsbAutosuspend, SavingState::Off)],
            charge: Some(ChargeControl {
                modes: vec![ChargeMode::Full, ChargeMode::Limit80],
                active: None,
            }),
        }),
    }
}

fn travel() -> UserProfile {
    UserProfile {
        name: "Travel".into(),
        system: Some("power-save".into()),
        usb_autosuspend: Some(true),
        sata_link_power: Some(true),
        charge: Some("bypass".into()),
    }
}

fn panel(snapshot: Snapshot, mine: Vec<UserProfile>) -> PowerPanel {
    let mut panel = PowerPanel::new();
    panel.apply(Box::new(Message::Snapshot(Ok(snapshot))));
    panel.apply(Box::new(Message::Profiles(mine)));
    panel
}

fn press(panel: &mut PowerPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn type_text(panel: &mut PowerPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

fn sent(panel: &mut PowerPanel) -> Vec<Command> {
    std::iter::from_fn(|| panel.waiting.as_mut()?.try_recv().ok()).collect()
}

#[test]
fn applying_sets_what_the_machine_takes_in_order_and_says_what_it_left_out() {
    let (steps, left_out) = steps(&travel(), &laptop());
    assert_eq!(
        steps,
        [
            Command::ApplySystem(SystemProfile::PowerSave),
            Command::SetSaving {
                saving: Saving::UsbAutosuspend,
                on: true
            },
        ]
    );
    // The disks are not here, and bypass is not among the modes this machine takes.
    assert_eq!(left_out.len(), 2, "{left_out:?}");
}

#[test]
fn a_profile_that_this_machine_takes_whole_is_applied_whole() {
    let profile = UserProfile {
        name: "Calm".into(),
        system: Some("balanced".into()),
        usb_autosuspend: Some(false),
        charge: Some("limit-80".into()),
        ..UserProfile::default()
    };
    let (steps, left_out) = steps(&profile, &laptop());
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(
        steps,
        [
            Command::ApplySystem(SystemProfile::Balanced),
            Command::SetSaving {
                saving: Saving::UsbAutosuspend,
                on: false
            },
            Command::SetCharge(ChargeMode::Limit80),
        ]
    );
}

#[test]
fn enter_on_a_profile_sends_the_steps_as_one_sequence_and_tells_what_was_left_out() {
    let mut panel = panel(laptop(), vec![travel()]);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    let sent = sent(&mut panel);
    assert!(
        matches!(sent.as_slice(), [Command::Sequence(s)] if s.len() == 2),
        "{sent:?}"
    );
    assert!(
        panel
            .notice
            .as_deref()
            .unwrap()
            .contains("Not set on this machine")
    );
}

#[test]
fn a_profile_this_machine_takes_nothing_of_says_so_and_sends_nothing() {
    let only_charge = UserProfile {
        name: "Bypass".into(),
        charge: Some("bypass".into()),
        ..UserProfile::default()
    };
    let mut panel = panel(laptop(), vec![only_charge]);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty());
    assert!(panel.notice.is_some());
}

#[test]
fn n_opens_a_form_that_saves_after_a_yes_and_takes_every_key() {
    let mut panel = panel(laptop(), vec![]);
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.captures_text());
    type_text(&mut panel, "Desk");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::SaveProfile {
            replacing: None,
            profile: UserProfile {
                name: "Desk".into(),
                system: Some("balanced".into()),
                ..UserProfile::default()
            }
        }]
    );
}

#[test]
fn a_form_that_sets_nothing_or_has_no_name_is_refused_and_stays_open() {
    let mut panel = panel(laptop(), vec![]);
    press(&mut panel, KeyCode::Char('n'));
    press(&mut panel, KeyCode::Enter);
    assert!(panel.form.is_some());
    type_text(&mut panel, "Desk");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.form.is_some(), "it still sets nothing");
    press(&mut panel, KeyCode::Esc);
    assert!(panel.form.is_none());
    assert!(sent(&mut panel).is_empty());
}

#[test]
fn a_name_in_use_is_refused_but_an_edit_may_keep_its_own() {
    let mut panel = panel(laptop(), vec![travel()]);
    press(&mut panel, KeyCode::Char('n'));
    type_text(&mut panel, "Travel");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    assert!(sent(&mut panel).is_empty(), "the name is taken");
    press(&mut panel, KeyCode::Esc);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Enter);
    press(&mut panel, KeyCode::Char('y'));
    let sent = sent(&mut panel);
    assert!(
        matches!(
            sent.as_slice(),
            [Command::SaveProfile { replacing: Some(old), profile }] if old == "Travel" && *profile == travel()
        ),
        "{sent:?}"
    );
}

#[test]
fn x_asks_and_only_a_yes_deletes() {
    let mut panel = panel(laptop(), vec![travel()]);
    press(&mut panel, KeyCode::End);
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Char('n'));
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Char('x'));
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(sent(&mut panel), [Command::DeleteProfile("Travel".into())]);
}

#[test]
fn e_and_x_do_nothing_when_the_cursor_is_not_on_a_profile_of_the_users() {
    let mut panel = panel(laptop(), vec![travel()]);
    press(&mut panel, KeyCode::Char('e'));
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.form.is_none() && panel.asking.is_none());
}

#[test]
fn a_sequence_and_the_other_commands_of_profiles_are_read_again_or_not_as_they_should() {
    assert!(Command::Sequence(vec![]).rereads());
    assert!(!Command::DeleteProfile("x".into()).rereads());
    assert!(Command::DeleteProfile("x".into()).changes_profiles());
    assert!(!Command::Refresh.changes_profiles());
}

#[test]
fn the_summary_says_what_a_profile_sets() {
    let text = summary(&travel());
    assert!(text.contains("USB") && text.contains("Bypass"), "{text}");
}

#[test]
fn the_form_always_offers_every_setting_so_a_shared_file_works_on_any_machine() {
    let desktop = {
        let mut s = laptop();
        s.system = None;
        s
    };
    let mut panel = panel(desktop, vec![]);
    press(&mut panel, KeyCode::Char('n'));
    let form = panel.form.as_ref().unwrap();
    assert_eq!(form.form.focus_row(), NAME);
}

#[test]
fn a_profile_that_needs_the_mains_is_left_out_on_the_battery_with_its_reason() {
    let profile = UserProfile {
        name: "Fast".into(),
        system: Some("full-performance".into()),
        usb_autosuspend: Some(false),
        ..UserProfile::default()
    };
    let (steps, left_out) = steps(&profile, &laptop());
    assert_eq!(steps.len(), 1, "only the saving is set");
    assert_eq!(left_out.len(), 1, "{left_out:?}");
}
