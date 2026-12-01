use sysdeck_core::host::process::RawProcess;

use super::*;

fn usage(pid: u32, name: &str, cpu: f64) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            name: name.into(),
            resident_bytes: 1,
            ..RawProcess::default()
        },
        cpu_percent: Some(cpu),
    }
}

fn pids(rows: &[Row]) -> Vec<u32> {
    rows.iter().map(|r| r.usage.process.pid).collect()
}

/// Four processes, busiest first: 20, 21, 1, 30.
fn view() -> ProcessView {
    ProcessView {
        list: Load::Ready(vec![
            usage(1, "init", 1.0),
            usage(20, "b", 50.0),
            usage(30, "a", 0.0),
            usage(21, "c", 7.0),
        ]),
        ..ProcessView::default()
    }
}

/// `count` equally idle processes, so the rows go by pid.
fn many(count: u32) -> ProcessView {
    ProcessView {
        list: Load::Ready((1..=count).map(|pid| usage(pid, "p", 0.0)).collect()),
        ..ProcessView::default()
    }
}

fn press(view: &mut ProcessView, codes: &[KeyCode]) {
    for code in codes {
        assert!(view.navigate(*code), "{code:?}");
    }
}

#[test]
fn there_are_no_rows_until_the_list_is_ready() {
    assert!(ProcessView::default().rows().is_empty());
    let failed = ProcessView {
        list: Load::Failed("no".into()),
        ..ProcessView::default()
    };
    assert!(failed.rows().is_empty());
}

#[test]
fn the_rows_follow_the_sort_and_the_filter() {
    let mut view = view();
    assert_eq!(pids(&view.rows()), [20, 21, 1, 30]);
    view.filter = "c".into();
    assert_eq!(pids(&view.rows()), [21]);
}

#[test]
fn the_selected_index_stays_inside_the_rows() {
    let mut view = view();
    view.selected = 2;
    assert_eq!(view.selected_index(4), 2);
    view.selected = 9;
    assert_eq!(view.selected_index(4), 3);
    assert_eq!(view.selected_index(0), 0);
}

#[test]
fn the_arrows_and_j_k_move_one_row_and_stop_at_both_ends() {
    let mut view = view();
    press(&mut view, &[KeyCode::Down, KeyCode::Char('j')]);
    assert_eq!(view.selected, 2);
    press(&mut view, &[KeyCode::Up, KeyCode::Char('k')]);
    assert_eq!(view.selected, 0);
    press(&mut view, &[KeyCode::Up]);
    assert_eq!(view.selected, 0);
    press(&mut view, &[KeyCode::Down; 9]);
    assert_eq!(view.selected, 3);
}

#[test]
fn the_page_keys_move_a_page() {
    let mut view = many(30);
    press(&mut view, &[KeyCode::PageDown]);
    assert_eq!(view.selected, PAGE);
    press(&mut view, &[KeyCode::PageDown]);
    assert_eq!(view.selected, 2 * PAGE);
    press(&mut view, &[KeyCode::PageDown]);
    assert_eq!(view.selected, 29, "the last row");
    press(&mut view, &[KeyCode::PageUp]);
    assert_eq!(view.selected, 29 - PAGE);
    press(&mut view, &[KeyCode::PageUp; 3]);
    assert_eq!(view.selected, 0);
}

#[test]
fn other_keys_do_not_move_the_selection() {
    let mut view = view();
    view.selected = 1;
    assert!(!view.navigate(KeyCode::Char('x')));
    assert!(!view.navigate(KeyCode::Enter));
    assert_eq!(view.selected, 1);
}

#[test]
fn moving_from_a_selection_left_past_the_end_starts_at_the_last_row() {
    let mut view = view();
    view.selected = 9;
    press(&mut view, &[KeyCode::Up]);
    assert_eq!(view.selected, 2);
}

#[test]
fn moving_in_an_empty_list_stays_on_the_first_row() {
    let mut view = ProcessView::default();
    press(&mut view, &[KeyCode::Down, KeyCode::PageDown]);
    assert_eq!(view.selected, 0);
}

#[test]
fn opening_the_detail_takes_the_highlighted_process() {
    let mut view = view();
    press(&mut view, &[KeyCode::Down]);
    assert!(view.open_detail());
    assert_eq!(view.detail.as_ref().unwrap().latest.process.pid, 21);
}

#[test]
fn there_is_no_detail_to_open_without_processes() {
    let mut view = ProcessView::default();
    assert!(!view.open_detail());
    assert!(view.detail.is_none());
}

#[test]
fn a_new_reading_replaces_the_list_and_feeds_the_open_detail() {
    let mut view = view();
    view.open_detail();
    view.receive(Ok(vec![usage(20, "b", 60.0)]));
    assert_eq!(pids(&view.rows()), [20]);
    assert_eq!(view.detail.as_ref().unwrap().cpu.values(), [50.0, 60.0]);
}

#[test]
fn a_failed_reading_is_kept_as_the_failure() {
    let mut view = view();
    view.receive(Err("gone".into()));
    assert_eq!(view.list, Load::Failed("gone".into()));
}
