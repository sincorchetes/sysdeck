use sysdeck_core::host::process::{ProcessUsage, RawProcess};

use super::*;

fn usage(cpu: Option<f64>, rss: u64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid: 42,
            parent: 7,
            name: "sshd".into(),
            command: "/usr/bin/sshd -D".into(),
            state: 'S',
            threads: 3,
            user: "root".into(),
            resident_bytes: rss,
            unit: Some("sshd.service".into()),
            ..RawProcess::default()
        },
        cpu_percent: cpu,
    }
}

fn text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

fn rendered(detail: &Detail) -> Vec<String> {
    lines(detail, 20).iter().map(text).collect()
}

#[test]
fn the_title_names_the_process() {
    let out = rendered(&Detail::open(&usage(Some(1.0), 10)));
    assert_eq!(out[0], "Process 42: sshd");
}

#[test]
fn every_field_has_its_name_and_value() {
    let out = rendered(&Detail::open(&usage(Some(1.0), 10)));
    for want in [
        "User      root",
        "State     S",
        "Parent    7",
        "Threads   3",
        "Unit      sshd.service",
        "Command   /usr/bin/sshd -D",
    ] {
        assert!(out.iter().any(|l| l == want), "{want} missing in {out:?}");
    }
}

#[test]
fn a_process_outside_any_unit_shows_a_dash() {
    let mut process = usage(Some(1.0), 10);
    process.process.unit = None;
    let out = rendered(&Detail::open(&process));
    assert!(out.iter().any(|l| l == "Unit      -"), "{out:?}");
}

#[test]
fn the_graph_titles_carry_the_latest_figure_and_the_peak() {
    let mut detail = Detail::open(&usage(Some(80.0), 2048));
    detail.observe(&[usage(Some(20.0), 1024)]);
    let out = rendered(&detail);
    assert!(out.iter().any(|l| l == "CPU 20.0%  peak 80.0%"), "{out:?}");
    assert!(
        out.iter().any(|l| l == "Memory 1.0 KiB  peak 2.0 KiB"),
        "{out:?}"
    );
}

#[test]
fn both_graphs_have_their_rows_at_the_asked_width() {
    let out = rendered(&Detail::open(&usage(Some(80.0), 2048)));
    let graphs: Vec<&String> = out
        .iter()
        .filter(|l| l.chars().all(|c| ('\u{2800}'..='\u{28FF}').contains(&c)) && !l.is_empty())
        .collect();
    assert_eq!(graphs.len(), 2 * GRAPH_ROWS, "{out:?}");
    assert!(graphs.iter().all(|l| l.chars().count() == 20));
}

#[test]
fn an_exited_process_says_so() {
    let mut detail = Detail::open(&usage(Some(1.0), 10));
    detail.observe(&[]);
    assert_eq!(rendered(&detail)[0], "Process 42: sshd · exited");
}

#[test]
fn the_cpu_graph_spans_at_least_one_core_and_grows_with_the_peak() {
    // Line 9 is the first row of the CPU graph; its last cell holds the newest readings.
    let paint = |detail: &Detail| lines(detail, 4)[9].spans[3].style.fg;
    // 50 % of a core is half the graph, so a lone reading is colored warn, not bad.
    let low = Detail::open(&usage(Some(50.0), 10));
    assert_eq!(paint(&low), Some(palette::warn()));
    // After a 400 % peak the same 100 % is a quarter of the graph: good.
    let mut high = Detail::open(&usage(Some(400.0), 10));
    high.cpu.push(100.0);
    high.cpu.push(100.0);
    assert_eq!(paint(&high), Some(palette::good()));
}

#[test]
fn the_labels_are_translated() {
    assert_eq!(
        t!("detail.title", locale = "es-ES", pid = 1, name = "init"),
        "Proceso 1: init"
    );
    assert_eq!(t!("field.user", locale = "es-ES"), "Usuario");
}
