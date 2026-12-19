use super::*;
use crate::work::{Read, Reply};
use ratatui::{Terminal, backend::TestBackend};
use std::sync::Arc;
use sysdeck_libvirt::{FakeHypervisor, Hypervisor, World};
use sysdeck_machine_spec::Connection;
use sysdeck_panel::{Focus, PanelView};

fn screen(panel: &mut MachinesPanel, height: u16) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(150, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn loaded(world: World) -> (MachinesPanel, Arc<FakeHypervisor>) {
    let hypervisor = Arc::new(FakeHypervisor::new(Connection::Session, world));
    let mut panel = MachinesPanel::new(hypervisor.clone());
    panel.apply(Box::new(Reply::List(hypervisor.list_domains())));
    (panel, hypervisor)
}

fn open_detail(panel: &mut MachinesPanel, hypervisor: &FakeHypervisor) {
    let jobs = panel.handle_key(crossterm::event::KeyCode::Enter, Focus::Work);
    assert_eq!(jobs.len(), 1);
    let uuid = panel.open.as_ref().unwrap().uuid;
    let read = crate::work::run(hypervisor, crate::work::Request::Detail(uuid));
    panel.apply(Box::new(read));
}

#[test]
fn the_list_shows_name_state_cpus_memory_and_flags() {
    let mut world = World::sample(3);
    world.domains[0].raw.state = 1;
    world.domains[0].raw.autostart = true;
    world.domains[1].raw.state = 6;
    world.domains[1].raw.memory_kib = 1536 * 1024;
    world.domains[2].raw.persistent = false;
    world.domains[2].raw.state = 3;
    let (mut panel, _) = loaded(world);
    let text = screen(&mut panel, 10);
    assert!(
        text.contains("Virtual machines (session connection · c: system)"),
        "{text}"
    );
    for expected in [
        "vm0",
        "running",
        "autostart",
        "vm1",
        "crashed",
        "1.5 GiB",
        "vm2",
        "paused",
        "transient",
        "2 GiB",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn each_flag_is_on_the_row_that_has_it_and_only_there() {
    let mut world = World::sample(3);
    world.domains[0].raw.autostart = true;
    world.domains[2].raw.persistent = false;
    let (mut panel, _) = loaded(world);
    let text = screen(&mut panel, 10);
    let rows: Vec<&str> = text.lines().collect();
    let row = |name: &str| rows.iter().find(|r| r.contains(name)).copied().unwrap();
    assert!(row("vm0").contains("autostart") && !row("vm0").contains("transient"));
    assert!(!row("vm1").contains("autostart") && !row("vm1").contains("transient"));
    assert!(row("vm2").contains("transient") && !row("vm2").contains("autostart"));
}

#[test]
fn the_line_under_the_panel_asks_the_question_and_tells_how_the_action_ended() {
    let mut world = World::sample(1);
    world.domains[0].raw.state = 1;
    let (mut panel, hypervisor) = loaded(world);
    panel.handle_key(crossterm::event::KeyCode::Char('f'), Focus::Work);
    let text = screen(&mut panel, 8);
    assert!(text.contains("Cut the power of \"vm0\"?"), "{text}");
    assert!(text.contains("y: yes"), "{text}");
    let jobs = panel.handle_key(crossterm::event::KeyCode::Char('y'), Focus::Work);
    assert_eq!(jobs.len(), 1);
    let pin = sysdeck_libvirt::Pin::new(
        panel.chosen.unwrap(),
        sysdeck_libvirt::DomainState::Running,
        None,
    );
    let reply = crate::work::run(
        hypervisor.as_ref(),
        crate::work::Request::Act(pin, sysdeck_libvirt::Action::ForceOff),
    );
    panel.apply(Box::new(reply));
    let text = screen(&mut panel, 8);
    assert!(text.contains("Machine powered off"), "{text}");
    assert!(!text.contains("Cut the power"), "{text}");
}

#[test]
fn a_notice_that_failed_is_shown_too() {
    let (mut panel, _) = loaded(World::sample(1));
    panel.handle_key(crossterm::event::KeyCode::Char('d'), Focus::Work);
    let text = screen(&mut panel, 8);
    assert!(text.contains("not possible in the state"), "{text}");
}

#[test]
fn only_the_chosen_row_has_the_highlight() {
    use ratatui::style::Modifier;
    let (mut panel, _) = loaded(World::sample(3));
    panel.handle_key(crossterm::event::KeyCode::Char('j'), Focus::Work);
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(150, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let bold = |y: u16| buffer[(5, y)].modifier.contains(Modifier::BOLD);
    // Row 0 is the title; the machines are on rows 1 to 3.
    assert_eq!((bold(1), bold(2), bold(3)), (false, true, false));
}

#[test]
fn a_clean_machine_has_no_line_about_what_is_not_shown() {
    let (mut panel, hypervisor) = loaded(World::sample(1));
    open_detail(&mut panel, &hypervisor);
    let text = screen(&mut panel, 14);
    assert!(text.contains("Machine"), "{text}");
    assert!(!text.contains("not shown"), "{text}");
}

#[test]
fn the_detail_names_the_machine_with_its_uuid_and_memory() {
    let (mut panel, hypervisor) = loaded(World::sample(2));
    panel.handle_key(crossterm::event::KeyCode::Char('j'), Focus::Work);
    open_detail(&mut panel, &hypervisor);
    let text = screen(&mut panel, 14);
    assert!(
        text.contains("vm1 · 10000000-0000-0000-0000-000000000002 · 2 GiB"),
        "{text}"
    );
}

#[test]
fn a_hostile_name_is_not_drawn_as_a_control_sequence() {
    let mut world = World::sample(1);
    world.domains[0].raw.name = "evil\u{1b}]52;c;AAAA\u{7}".into();
    let (mut panel, _) = loaded(world);
    let text = screen(&mut panel, 6);
    assert!(text.contains("evil"), "{text}");
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
}

#[test]
fn nothing_defined_says_so() {
    let (mut panel, _) = loaded(World::default());
    assert!(screen(&mut panel, 6).contains("No virtual machine is defined"));
}

#[test]
fn before_the_first_answer_it_says_it_is_reading() {
    let hypervisor = Arc::new(FakeHypervisor::new(Connection::Session, World::default()));
    let mut panel = MachinesPanel::new(hypervisor);
    assert!(screen(&mut panel, 6).contains("Reading the machines"));
}

#[test]
fn each_way_libvirt_can_be_missing_has_its_own_message_and_no_table() {
    let cases = [
        (
            HvError::Unavailable(Unavailable::NotInstalled),
            "libvirt-dbus is not installed",
        ),
        (
            HvError::Unavailable(Unavailable::NotRunning),
            "libvirt is not running",
        ),
        (HvError::TimedOut, "running but did not answer in time"),
        (HvError::Denied, "not allowed to read"),
        (HvError::NotFound, "does not exist any more"),
        (HvError::Malformed("x"), "could not be read"),
        (
            HvError::failed("Failed to connect socket\u{1b}[31m"),
            "libvirt says: Failed to connect socket",
        ),
    ];
    for (error, words) in cases {
        let (mut panel, _) = loaded(World::sample(2));
        panel.apply(Box::new(Reply::List(Err(error))));
        let text = screen(&mut panel, 6);
        assert!(text.contains(words), "{words}: {text}");
        assert!(
            !text.contains("vm0") && !text.contains("Virtual machines (session"),
            "{text}"
        );
        assert!(!text.contains('\u{1b}'), "{text:?}");
    }
}

#[test]
fn the_detail_shows_the_hardware_under_the_list() {
    let mut world = World::sample(2);
    world.domains[1].xml_inactive = b"<domain type='kvm'><name>vm1</name>\
        <memory unit='KiB'>1048576</memory><vcpu>2</vcpu>\
        <os><type arch='x86_64' machine='q35'>hvm</type></os>\
        <devices><disk type='file' device='disk'><driver name='qemu' type='qcow2'/><source file='/home/u/.local/share/libvirt/images/a.qcow2'/>\
        <target dev='vda' bus='virtio'/></disk></devices></domain>"
        .to_vec();
    let (mut panel, hypervisor) = loaded(world);
    panel.handle_key(crossterm::event::KeyCode::Char('j'), Focus::Work);
    open_detail(&mut panel, &hypervisor);
    let text = screen(&mut panel, 24);
    for expected in [
        "vm1",
        "Machine",
        "q35",
        "Memory",
        "Boot order",
        "Disk",
        "virtio",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    assert!(text.contains("vm0"), "the list stays: {text}");
}

#[test]
fn a_detail_that_is_not_there_yet_says_it_is_reading() {
    let (mut panel, _) = loaded(World::sample(1));
    panel.handle_key(crossterm::event::KeyCode::Enter, Focus::Work);
    let text = screen(&mut panel, 12);
    assert!(text.matches("Reading the machines").count() == 1, "{text}");
}

#[test]
fn a_detail_that_cannot_be_read_and_a_failed_one_are_said() {
    let (mut panel, _) = loaded(World::sample(1));
    panel.handle_key(crossterm::event::KeyCode::Enter, Focus::Work);
    let uuid = panel.open.as_ref().unwrap().uuid;
    panel.apply(Box::new(Reply::Detail(uuid, Ok(Read::Unreadable))));
    assert!(screen(&mut panel, 12).contains("could not be read"));
    panel.apply(Box::new(Reply::Detail(uuid, Err(HvError::NotFound))));
    assert!(screen(&mut panel, 12).contains("does not exist any more"));
}

#[test]
fn a_locked_machine_says_why_and_what_is_not_shown() {
    let mut world = World::sample(1);
    world.domains[0].xml_inactive = b"<domain type='kvm'><name>vm0</name>\
        <memory unit='KiB'>1048576</memory><vcpu>1</vcpu>\
        <os><type arch='x86_64' machine='q35'>hvm</type></os>\
        <devices><hostdev mode='subsystem' type='pci' managed='yes'/><watchdog model='i6300esb'/></devices>\
        </domain>"
        .to_vec();
    let (mut panel, hypervisor) = loaded(world);
    open_detail(&mut panel, &hypervisor);
    let text = screen(&mut panel, 24);
    assert!(
        text.contains("Locked:") && text.contains("A host device is given"),
        "{text}"
    );
    assert!(
        text.contains("elements of its description are not shown"),
        "{text}"
    );
}

#[test]
fn the_system_connection_is_named_and_its_failures_say_polkit_and_the_socket() {
    let cases = [
        (
            HvError::Unavailable(Unavailable::NotInstalled),
            "/run/libvirt/libvirt-sock",
        ),
        (HvError::Denied, "org.libvirt.unix.manage"),
    ];
    for (error, words) in cases {
        let hypervisor = Arc::new(FakeHypervisor::new(Connection::System, World::sample(1)));
        let mut panel = MachinesPanel::new(hypervisor);
        panel.apply(Box::new(Reply::List(Err(error))));
        let text = screen(&mut panel, 6);
        assert!(text.contains(words), "{words}: {text}");
    }
    let hypervisor = Arc::new(FakeHypervisor::new(Connection::System, World::sample(1)));
    let mut panel = MachinesPanel::new(hypervisor.clone());
    panel.apply(Box::new(Reply::List(hypervisor.list_domains())));
    let text = screen(&mut panel, 6);
    assert!(
        text.contains("Virtual machines (system connection · c: session)"),
        "{text}"
    );
}
