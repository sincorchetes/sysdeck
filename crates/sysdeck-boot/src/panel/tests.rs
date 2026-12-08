use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::{
    bus::Next,
    efi::{Entry, Menu},
    read::{Firmware, Parameters, SecureBoot},
};

fn firmware() -> Firmware {
    let entry = |number, title: &str| Entry {
        number,
        title: title.into(),
        active: true,
    };
    Firmware {
        uefi: true,
        secure_boot: SecureBoot::Enabled,
        loader: Some("systemd-boot".into()),
        booted: Some("a.conf".into()),
        parameters: vec!["quiet".into(), "root=/dev/sda1".into()],
        tool: Parameters::CmdlineFile,
        menu: Menu {
            entries: vec![entry(0, "Linux"), entry(1, "Windows")],
            order: vec![0, 1],
            current: Some(0),
            ..Menu::default()
        },
        ..Firmware::default()
    }
}

fn with(firmware: Firmware, can_entry: bool, pending: bool) -> BootPanel {
    let mut panel = BootPanel::default();
    panel.apply(Box::new(Snapshot {
        firmware,
        next: Some(Next {
            entries: vec!["a.conf".into(), "b.conf".into()],
            entry: pending.then(|| "b.conf".into()),
            can_entry,
            can_setup: true,
            firmware_setup: false,
        }),
        failure: None,
        chosen: false,
    }));
    panel
}

fn loaded(can_entry: bool, pending: bool) -> BootPanel {
    with(firmware(), can_entry, pending)
}

fn press(panel: &mut BootPanel, code: KeyCode) -> usize {
    panel.handle_key(code, Focus::Work).len()
}

fn type_in(panel: &mut BootPanel, text: &str) {
    for c in text.chars() {
        press(panel, KeyCode::Char(c));
    }
}

/// The command written after a `y`.
fn written(panel: &mut BootPanel) -> Option<String> {
    assert_eq!(panel.take_command(), None);
    press(panel, KeyCode::Char('y'));
    panel.take_command()
}

fn screen(panel: &mut BootPanel) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 30)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let cells = terminal.backend().buffer().content();
    cells.iter().map(|c| c.symbol()).collect()
}

#[test]
fn an_entry_is_chosen_for_next_time_only_after_a_yes() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Char('j'));
    assert_eq!(press(&mut panel, KeyCode::Enter), 0);
    assert_eq!(panel.asking, Some(Choice::Entry("b.conf".into())));
    assert_eq!(press(&mut panel, KeyCode::Char('y')), 1);
    assert_eq!(press(&mut panel, KeyCode::Enter), 0);
    assert!(panel.asking.is_none(), "one thing at a time");
}

#[test]
fn what_the_machine_does_not_take_is_said_and_not_asked() {
    let mut panel = loaded(false, false);
    press(&mut panel, KeyCode::Enter);
    assert!(panel.asking.is_none() && panel.note.is_some());
    press(&mut panel, KeyCode::Char('c'));
    assert!(panel.asking.is_none(), "nothing was chosen to take back");
    let mut panel = loaded(true, true);
    press(&mut panel, KeyCode::Char('c'));
    assert_eq!(panel.asking, Some(Choice::Nothing));
}

#[test]
fn a_command_is_written_only_after_a_yes_and_never_run() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Char('d'));
    assert!(screen(&mut panel).contains("sudo bootctl set-default a.conf"));
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo bootctl set-default a.conf")
    );
    press(&mut panel, KeyCode::Char('d'));
    press(&mut panel, KeyCode::Char('n'));
    assert_eq!(panel.take_command(), None);
}

#[test]
fn the_timeout_is_typed_and_checked() {
    let mut panel = loaded(true, false);
    type_in(&mut panel, "t999");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.handoff.is_none() && panel.note.is_some());
    type_in(&mut panel, "t3");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo bootctl set-timeout 3")
    );
}

#[test]
fn grubs_entries_are_listed_and_chosen_with_its_commands() {
    let mut grub = firmware();
    grub.loader = Some("GRUB".into());
    grub.grub_command = Some("sudo update-grub");
    grub.grub_entries = vec!["Debian".into()];
    let mut panel = with(grub, false, false);
    assert!(screen(&mut panel).contains("Debian"));
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo grub-reboot 'Debian'")
    );
}

#[test]
fn the_firmware_order_is_prepared_and_then_written() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Tab);
    assert!(screen(&mut panel).contains("Windows"));
    press(&mut panel, KeyCode::Char('w'));
    assert!(panel.handoff.is_none(), "nothing was moved");
    press(&mut panel, KeyCode::Char('J'));
    assert_eq!(panel.cursor, 1);
    press(&mut panel, KeyCode::Char('w'));
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo efibootmgr -o 0001,0000")
    );
}

#[test]
fn deleting_a_firmware_entry_takes_its_number() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Char('j'));
    type_in(&mut panel, "x0001");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo efibootmgr -b 0001 -B")
    );
}

#[test]
fn parameters_are_added_and_the_essential_ones_are_not_removed() {
    let mut panel = loaded(true, false);
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('x'));
    assert!(panel.handoff.is_none() && panel.note.is_some());
    type_in(&mut panel, "anowatchdog");
    press(&mut panel, KeyCode::Enter);
    assert!(written(&mut panel).unwrap().contains("nowatchdog"));
}

#[test]
fn secure_boot_shows_its_keys_and_writes_its_tool() {
    let mut with_sbctl = firmware();
    with_sbctl.sbctl = true;
    with_sbctl.keys.allowed = 7;
    let mut panel = with(with_sbctl, true, false);
    press(&mut panel, KeyCode::BackTab);
    assert!(screen(&mut panel).contains("(db): 7"));
    press(&mut panel, KeyCode::Char('E'));
    assert!(panel.handoff.is_none(), "not in setup mode");
    press(&mut panel, KeyCode::Char('s'));
    assert_eq!(written(&mut panel).as_deref(), Some("sudo sbctl status"));
}

#[test]
fn a_bios_machine_has_no_firmware_or_secure_boot_tab() {
    let mut bios = firmware();
    bios.uefi = false;
    let mut panel = with(bios, true, false);
    press(&mut panel, KeyCode::Tab);
    assert_eq!(panel.tab, Tab::Kernel);
    press(&mut panel, KeyCode::Tab);
    assert_eq!(panel.tab, Tab::Loader);
}

#[test]
fn a_default_that_is_gone_is_said_to_be() {
    let mut panel = loaded(true, false);
    panel.data.as_mut().unwrap().firmware.default = Some("old.conf".into());
    assert!(screen(&mut panel).contains("no longer among"));
    panel.data.as_mut().unwrap().firmware.default = Some("a.conf".into());
    assert!(!screen(&mut panel).contains("no longer among"));
}

#[test]
fn a_declarative_system_is_told_so_and_shown_its_lines() {
    let mut panel = loaded(true, false);
    panel.declarative = true;
    press(&mut panel, KeyCode::Char('d'));
    assert!(panel.handoff.is_none() && panel.note.is_some());
    assert!(panel.nixos().unwrap().contains("systemd-boot.enable"));
}

#[test]
fn reordering_never_adds_an_entry_to_the_boot_order() {
    let mut spare = firmware();
    spare.menu.entries.push(Entry {
        number: 7,
        title: "Old".into(),
        active: true,
    });
    let mut panel = with(spare, true, false);
    press(&mut panel, KeyCode::Tab);
    assert!(screen(&mut panel).contains("not in the boot order"));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Char('J'));
    assert!(panel.order.is_none(), "it cannot go past the order");
    press(&mut panel, KeyCode::Char('K'));
    press(&mut panel, KeyCode::Char('w'));
    assert_eq!(
        written(&mut panel).as_deref(),
        Some("sudo efibootmgr -o 0001,0000")
    );
}
