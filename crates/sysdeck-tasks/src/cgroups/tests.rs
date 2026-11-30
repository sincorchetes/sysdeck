use super::*;

fn unit(name: &str, cgroup: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        cgroup: cgroup.into(),
        memory_bytes: Some(memory),
        ..UnitUsage::default()
    }
}

/// A small machine: two slices, a service in each, and a scope inside the user's.
fn machine() -> Vec<UnitUsage> {
    vec![
        unit(
            "session-2.scope",
            "/user.slice/user-1000.slice/session-2.scope",
            5,
        ),
        unit("sshd.service", "/system.slice/sshd.service", 20),
        unit("user.slice", "/user.slice", 100),
        unit("system.slice", "/system.slice", 300),
        unit("user-1000.slice", "/user.slice/user-1000.slice", 90),
        unit("nginx.service", "/system.slice/nginx.service", 40),
    ]
}

fn shown<'a>(rows: &[Row<'a>]) -> Vec<(&'a str, usize)> {
    rows.iter()
        .map(|r| (r.usage.name.as_str(), r.depth))
        .collect()
}

fn ready(units: Vec<UnitUsage>) -> CgroupView {
    CgroupView {
        list: Load::Ready(CgroupReading {
            units,
            user_manager: true,
        }),
        ..CgroupView::default()
    }
}

#[test]
fn every_cgroup_follows_its_parent_and_the_siblings_go_by_the_key() {
    let units = machine();

    let rows = arrange(&units, SortKey::Memory, &HashSet::new());

    assert_eq!(
        shown(&rows),
        [
            ("system.slice", 0),
            ("nginx.service", 1),
            ("sshd.service", 1),
            ("user.slice", 0),
            ("user-1000.slice", 1),
            ("session-2.scope", 2),
        ]
    );
}

#[test]
fn by_name_the_siblings_go_from_a_to_z() {
    let units = machine();

    let rows = arrange(&units, SortKey::Name, &HashSet::new());

    assert_eq!(
        shown(&rows)[..3],
        [
            ("system.slice", 0),
            ("nginx.service", 1),
            ("sshd.service", 1)
        ]
    );
}

#[test]
fn only_a_cgroup_with_others_inside_has_children() {
    let units = machine();

    let rows = arrange(&units, SortKey::Memory, &HashSet::new());

    let with: Vec<_> = rows
        .iter()
        .filter(|r| r.has_children)
        .map(|r| r.usage.name.as_str())
        .collect();
    assert_eq!(with, ["system.slice", "user.slice", "user-1000.slice"]);
}

#[test]
fn nothing_is_shown_inside_a_folded_cgroup() {
    let units = machine();
    let folded = HashSet::from(["/user.slice".to_owned()]);

    let rows = arrange(&units, SortKey::Memory, &folded);

    assert_eq!(
        shown(&rows),
        [
            ("system.slice", 0),
            ("nginx.service", 1),
            ("sshd.service", 1),
            ("user.slice", 0),
        ]
    );
    assert!(
        rows[3].has_children,
        "it still says it has something inside"
    );
}

#[test]
fn a_cgroup_without_a_listed_parent_sits_under_the_nearest_ancestor_that_is_listed() {
    let units = vec![
        unit("user.slice", "/user.slice", 1),
        // user-1000.slice is not listed.
        unit(
            "session-2.scope",
            "/user.slice/user-1000.slice/session-2.scope",
            1,
        ),
        unit("lonely.service", "/elsewhere/lonely.service", 1),
    ];

    let rows = arrange(&units, SortKey::Name, &HashSet::new());

    assert_eq!(
        shown(&rows),
        [
            ("lonely.service", 0),
            ("user.slice", 0),
            ("session-2.scope", 1)
        ]
    );
}

#[test]
fn the_root_slice_holds_everything_when_it_is_listed() {
    let units = vec![
        unit("system.slice", "/system.slice", 1),
        unit("-.slice", "/", 9),
    ];

    let rows = arrange(&units, SortKey::Name, &HashSet::new());

    assert_eq!(shown(&rows), [("-.slice", 0), ("system.slice", 1)]);
}

#[test]
fn a_cgroup_listed_twice_is_shown_once() {
    let units = vec![
        unit("a.slice", "/a.slice", 1),
        unit("also-a.slice", "/a.slice", 2),
    ];

    let rows = arrange(&units, SortKey::Name, &HashSet::new());

    assert_eq!(shown(&rows), [("a.slice", 0)]);
}

#[test]
fn there_are_no_rows_until_the_reading_is_ready() {
    for list in [Load::Idle, Load::Loading, Load::Failed("x".into())] {
        let view = CgroupView {
            list,
            ..CgroupView::default()
        };
        assert!(view.rows().is_empty());
    }
}

#[test]
fn the_arrows_and_j_k_move_one_row_and_stop_at_both_ends() {
    let mut view = ready(machine());
    for code in [KeyCode::Down, KeyCode::Char('j')] {
        assert!(view.navigate(code));
    }
    assert_eq!(view.selected, 2);
    for _ in 0..20 {
        view.navigate(KeyCode::Down);
    }
    assert_eq!(view.selected, 5);
    for _ in 0..20 {
        view.navigate(KeyCode::Char('k'));
    }
    assert_eq!(view.selected, 0);
    assert!(!view.navigate(KeyCode::Char('x')));
}

#[test]
fn the_page_keys_move_a_page_and_stop_inside_the_rows() {
    let mut view = ready(machine());
    view.navigate(KeyCode::PageDown);
    assert_eq!(view.selected, 5, "six rows are fewer than a page");
    view.navigate(KeyCode::PageUp);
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
    view.sort = SortKey::Memory;

    view.toggle_fold(); // system.slice
    assert_eq!(view.rows().len(), 4);
    assert!(view.folded.contains("/system.slice"));

    view.toggle_fold();
    assert_eq!(view.rows().len(), 6);
    assert!(view.folded.is_empty());
}

#[test]
fn a_cgroup_with_nothing_inside_cannot_be_folded() {
    let mut view = ready(machine());
    view.sort = SortKey::Memory;
    view.selected = 1; // nginx.service

    view.toggle_fold();

    assert!(view.folded.is_empty());
}

#[test]
fn folding_with_no_rows_does_nothing() {
    let mut view = CgroupView::default();
    view.toggle_fold();
    assert!(view.folded.is_empty());
}
