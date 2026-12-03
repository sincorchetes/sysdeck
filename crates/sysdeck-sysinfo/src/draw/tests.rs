use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::model::{Cpu, Os};
use sysdeck_panel::PanelView;

fn machine() -> Info {
    let v = |name: &str, status, detail: &str| Vulnerability {
        name: name.into(),
        status,
        detail: detail.into(),
    };
    Info {
        os: Os {
            name: "NixOS 26.05".into(),
            id: "nixos".into(),
            version: "26.05".into(),
        },
        kernel: "6.18.63".into(),
        cpu: Cpu {
            model: "AMD Ryzen 7 7840U".into(),
            vendor: "AuthenticAMD".into(),
            threads: 16,
        },
        smt: Some(true),
        mitigations_arg: None,
        vulnerabilities: vec![
            v("meltdown", Status::NotAffected, "Not affected"),
            v(
                "mmio_stale_data",
                Status::Vulnerable,
                "Vulnerable: no microcode",
            ),
            v("spectre_v2", Status::Mitigated, "Mitigation: Retpolines"),
        ],
    }
}

fn screen(panel: &mut SysinfoPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn with(info: Info) -> SysinfoPanel {
    let mut panel = SysinfoPanel::new();
    panel.status = Load::Ready(info);
    panel
}

#[test]
fn the_logo_the_machine_and_its_weaknesses_are_drawn() {
    let mut panel = with(machine());
    let text = screen(&mut panel, 100, 24);
    for wanted in [
        "NixOS 26.05 26.05",
        "6.18.63",
        "AMD Ryzen 7 7840U (16 threads)",
        "two (SMT on)",
        "CPU vulnerabilities",
        "1 mitigated",
        "1 not affected",
        "1 vulnerable",
        "spectre_v2",
        "//",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
}

#[test]
fn what_the_kernel_said_about_the_selected_weakness_is_shown_whole() {
    let mut panel = with(machine());
    panel.selected = 1;
    assert!(screen(&mut panel, 100, 24).contains("Vulnerable: no microcode"));
}

#[test]
fn mitigations_turned_off_on_the_command_line_are_a_warning() {
    let mut info = machine();
    info.mitigations_arg = Some("off".into());
    let text = screen(&mut with(info), 120, 24);
    assert!(text.contains("mitigations=off"), "{text}");
    assert!(text.contains("turned off"), "{text}");
    assert!(!screen(&mut with(machine()), 120, 24).contains("turned off"));
}

#[test]
fn a_kernel_that_reports_no_weaknesses_says_so() {
    let mut info = machine();
    info.vulnerabilities.clear();
    assert!(screen(&mut with(info), 100, 24).contains("lists none"));
}

#[test]
fn a_distribution_without_a_logo_of_its_own_gets_the_penguin() {
    let mut info = machine();
    info.os.id = "unknown".into();
    assert!(screen(&mut with(info), 100, 24).contains("|o_o |"));
}

#[test]
fn the_state_before_and_after_is_told() {
    let mut panel = SysinfoPanel::new();
    assert!(screen(&mut panel, 80, 6).contains("Reading the machine"));
    panel.status = Load::Failed("no files".into());
    assert!(screen(&mut panel, 80, 6).contains("no files"));
}

#[test]
fn a_terminal_too_small_for_the_logo_does_not_panic() {
    let mut panel = with(machine());
    for (w, h) in [(10, 3), (30, 1), (1, 1), (0, 0)] {
        let _ = screen(&mut panel, w, h);
    }
}

#[test]
fn a_long_list_keeps_the_cursor_in_view() {
    let mut info = machine();
    info.vulnerabilities = (0..40)
        .map(|n| Vulnerability {
            name: format!("weak{n:02}"),
            status: Status::Mitigated,
            detail: String::new(),
        })
        .collect();
    let mut panel = with(info);
    panel.selected = 39;
    assert!(screen(&mut panel, 100, 20).contains("weak39"));
}
