//! Optimized builds are left to the user.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Change, Info, Package, PackageId};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    act::Act,
    testing::{press, ready, sent},
};

fn planned(arch: &str) -> PackagesPanel {
    let mut panel = ready(FEDORA);
    panel.daemon.as_mut().unwrap().backend = "alpm".into();
    let id = PackageId::parse(&format!("gimp;3;{arch};extra-v4")).unwrap();
    let act = Act::Packages(Change::Install(vec![id.clone()]));
    panel.start(act.clone());
    let _ = sent(&mut panel);
    panel.apply(Box::new(Message::Plan {
        act,
        result: Ok(vec![Package {
            info: Info::Installing,
            id,
            summary: String::new(),
        }]),
    }));
    panel
}

#[test]
fn an_optimized_build_is_offered_as_a_command_only_with_a_yes() {
    let mut panel = planned("x86_64_v4");
    assert!(panel.captures_text() && panel.take_command().is_none());
    press(&mut panel, KeyCode::Char('y'));
    assert_eq!(
        panel.take_command().as_deref(),
        Some("sudo pacman -S extra-v4/gimp")
    );
    assert!(sent(&mut panel).is_empty(), "PackageKit installs nothing");

    let mut panel = planned("x86_64_v4");
    press(&mut panel, KeyCode::Char('n'));
    assert!(panel.take_command().is_none() && panel.stage == Stage::Idle);
}

#[test]
fn a_generic_build_goes_through_packagekit() {
    let panel = planned("x86_64");
    assert!(matches!(panel.stage, Stage::Confirming(..)));
}
