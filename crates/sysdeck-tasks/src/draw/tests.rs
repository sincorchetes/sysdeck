use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::HostUsage;
use sysdeck_panel::PanelView;

use super::*;
use crate::panel::Message;

fn render(panel: &mut TasksPanel, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn unit(name: &str, cpu: f64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cpu_percent: Some(cpu),
        memory_bytes: Some(2048),
        tasks: Some(4),
        ..UnitUsage::default()
    }
}

fn with(units: Vec<UnitUsage>) -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Usage(Ok(units))));
    panel
}

#[test]
fn before_the_first_sample_it_says_it_is_loading() {
    let out = render(&mut TasksPanel::new(), 80, 6);
    assert!(out.contains("Loading services…"), "{out}");
    assert!(out.contains("Sorted by: CPU"), "{out}");
    assert!(
        !out.contains("SERVICE"),
        "no header without services: {out}"
    );
}

#[test]
fn a_failure_shows_its_reason() {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Usage(Err("no bus".into()))));
    let out = render(&mut panel, 80, 6);
    assert!(out.contains("Could not read the services: no bus"), "{out}");
}

#[test]
fn no_services_says_so() {
    let out = render(&mut with(vec![]), 80, 6);
    assert!(out.contains("No running services."), "{out}");
    assert!(!out.contains("SERVICE"), "{out}");
}

#[test]
fn services_are_listed_under_a_header_busiest_first() {
    let mut panel = with(vec![unit("idle.service", 0.5), unit("busy.service", 75.0)]);
    let out = render(&mut panel, 90, 8);
    for want in ["SERVICE", "CPU", "MEMORY", "TASKS", "IO READ", "IO WRITE"] {
        assert!(out.contains(want), "{want} missing in {out}");
    }
    let busy = out.find("busy").expect("busy listed");
    let idle = out.find("idle").expect("idle listed");
    assert!(busy < idle, "{out}");
    assert!(out.contains("75.0%") && out.contains("2.0 KiB"), "{out}");
    assert!(!out.contains(".service"), "the suffix is dropped: {out}");
}

#[test]
fn the_header_names_the_active_sort_key() {
    let mut panel = with(vec![unit("a.service", 1.0)]);
    panel.sort = SortKey::Io;
    assert!(render(&mut panel, 90, 6).contains("Sorted by: I/O"));
}

#[test]
fn every_sort_key_has_a_label() {
    for (key, want) in [
        (SortKey::Cpu, "CPU"),
        (SortKey::Memory, "memory"),
        (SortKey::Tasks, "tasks"),
        (SortKey::Io, "I/O"),
        (SortKey::Name, "name"),
    ] {
        assert_eq!(sort_label(key), want);
    }
}

#[test]
fn the_header_stays_while_the_services_scroll() {
    let units = (0..30)
        .map(|i| unit(&format!("svc{i:02}.service"), 30.0 - f64::from(i)))
        .collect();
    let mut panel = with(units);
    for _ in 0..3 {
        panel.handle_key(
            crossterm::event::KeyCode::PageDown,
            sysdeck_panel::Focus::Work,
        );
    }
    let out = render(&mut panel, 90, 8);
    assert!(
        out.contains("Sorted by") && out.contains("SERVICE"),
        "{out}"
    );
    assert!(out.contains("svc29") && !out.contains("svc00"), "{out}");
}

fn host(cores: usize) -> HostUsage {
    HostUsage {
        cores: vec![Some(42.0); cores],
        ..HostUsage::default()
    }
}

#[test]
fn the_meters_sit_above_the_sort_line_and_the_services() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Ok(host(2)))));
    let out = render(&mut panel, 90, 12);
    let meters = out.find("42.0%").expect("meters drawn");
    let sorted = out.find("Sorted by").expect("sort line drawn");
    let service = out.find("busy").expect("services drawn");
    assert!(meters < sorted && sorted < service, "{out}");
    assert!(out.contains("Load average:"), "{out}");
}

#[test]
fn a_machine_failure_does_not_hide_the_services() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Err("no proc".into()))));
    let out = render(&mut panel, 90, 8);
    assert!(
        out.contains("Could not read the machine's figures: no proc"),
        "{out}"
    );
    assert!(out.contains("busy"), "{out}");
}

#[test]
fn many_cores_never_push_the_services_off_a_short_terminal() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Ok(host(64)))));
    let out = render(&mut panel, 40, 12); // 64 one-column meters would need 67 rows
    assert!(out.contains("Sorted by") && out.contains("busy"), "{out}");
}

#[test]
fn without_a_reading_the_layout_is_the_same_as_before() {
    let out = render(&mut with(vec![unit("a.service", 1.0)]), 90, 4);
    assert!(out.lines().next().unwrap().contains("Sorted by"), "{out}");
}

#[test]
fn a_long_name_is_cut_to_fit_the_terminal() {
    let mut panel = with(vec![unit(
        "a-service-with-a-really-quite-long-name-indeed.service",
        1.0,
    )]);
    let out = render(&mut panel, 75, 5);
    assert!(out.contains('…'), "{out}");
}

fn first_line_with(out: &str, text: &str) -> usize {
    out.lines()
        .position(|line| line.contains(text))
        .unwrap_or_else(|| panic!("{text} missing in {out}"))
}

#[test]
fn a_tall_terminal_draws_the_cpu_graph_on_top() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Ok(host(2)))));
    let out = render(&mut panel, 90, 24);
    assert_eq!(first_line_with(&out, "CPU history 42.0%"), 0, "{out}");
    assert!(
        out.contains('\u{2800}') || out.contains('\u{28FF}'),
        "{out}"
    );
    assert!(first_line_with(&out, "Sorted by") > 4, "{out}");
}

#[test]
fn a_short_terminal_leaves_the_graph_out() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Ok(host(2)))));
    assert!(!render(&mut panel, 90, 23).contains("CPU history"));
}

#[test]
fn without_a_cpu_reading_there_is_no_graph() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    let unread = HostUsage {
        cores: vec![None; 2],
        ..HostUsage::default()
    };
    panel.apply(Box::new(Message::Host(Ok(unread))));
    assert!(!render(&mut panel, 90, 30).contains("CPU history"));
}

#[test]
fn the_graph_leaves_half_of_the_rest_to_the_meters() {
    let mut panel = with(vec![unit("busy.service", 75.0)]);
    panel.apply(Box::new(Message::Host(Ok(host(64)))));
    let out = render(&mut panel, 40, 24);
    // 4 lines of graph, then at most (24 - 4) / 2 = 10 of meters.
    assert_eq!(first_line_with(&out, "Sorted by"), 14, "{out}");
}
