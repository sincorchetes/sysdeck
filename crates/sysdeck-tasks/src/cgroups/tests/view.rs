use super::*;

#[test]
fn there_are_no_rows_until_the_reading_is_ready() {
    for list in [Load::Idle, Load::Loading, Load::Failed("x".into())] {
        let view = CgroupView {
            list,
            ..CgroupView::default()
        };
        assert!(view.rows(&[]).is_empty());
    }
}

#[test]
fn the_arrows_and_j_k_move_one_row_and_stop_at_both_ends() {
    let mut view = ready(machine());
    for code in [KeyCode::Down, KeyCode::Char('j')] {
        assert!(view.navigate(code, &[]));
    }
    assert_eq!(view.selected, 2);
    for _ in 0..20 {
        view.navigate(KeyCode::Down, &[]);
    }
    assert_eq!(view.selected, 5);
    for _ in 0..20 {
        view.navigate(KeyCode::Char('k'), &[]);
    }
    assert_eq!(view.selected, 0);
    assert!(!view.navigate(KeyCode::Char('x'), &[]));
}

#[test]
fn the_page_keys_move_a_page_and_stop_inside_the_rows() {
    let mut view = ready(machine());
    view.navigate(KeyCode::PageDown, &[]);
    assert_eq!(view.selected, 5, "six rows are fewer than a page");
    view.navigate(KeyCode::PageUp, &[]);
    assert_eq!(view.selected, 0);
}

#[test]
fn the_selected_index_stays_inside_the_rows() {
    let view = CgroupView {
        selected: 40,
        ..ready(machine())
    };
    assert_eq!(view.selected_index(6), 5);
    assert_eq!(view.selected_index(0), 0);
}

#[test]
fn folding_hides_what_is_inside_and_folding_again_shows_it() {
    let mut view = ready(machine());

    view.toggle_fold(&[]); // system.slice
    assert_eq!(view.rows(&[]).len(), 4);
    assert!(view.folded.contains("/system.slice"));

    view.toggle_fold(&[]);
    assert_eq!(view.rows(&[]).len(), 6);
    assert!(view.folded.is_empty());
}

#[test]
fn a_cgroup_with_nothing_inside_and_a_process_cannot_be_folded() {
    let mut view = ready(machine());
    view.selected = 1; // nginx.service
    view.toggle_fold(&[]);
    assert!(view.folded.is_empty());

    let mut view = ready(vec![unit("a.service", "/a.service", 1)]);
    view.selected = 1; // the process
    view.toggle_fold(&[process(4, "p", "/a.service", 0.0)]);
    assert!(view.folded.is_empty());
}

#[test]
fn folding_with_no_rows_does_nothing() {
    let mut view = CgroupView::default();
    view.toggle_fold(&[]);
    assert!(view.folded.is_empty());
}
