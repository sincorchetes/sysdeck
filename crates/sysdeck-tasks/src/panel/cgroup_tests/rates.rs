//! Disk and network rates in the tree, the filter for what is active, and which columns
//! fit the width.

use sysdeck_core::rates::Rates;

use super::*;

/// A tree of a busy unit, an idle one and a process in each.
pub(super) fn with_activity() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    let busy = UnitUsage {
        cpu_percent: Some(30.0),
        rates: Rates {
            io_read: Some(2048.0),
            io_write: Some(5.0 * 1024.0 * 1024.0),
            net_in: Some(1536.0),
            net_out: Some(0.0),
        },
        ..unit("busy.service", "/busy.service", 40)
    };
    let quiet = UnitUsage {
        cpu_percent: Some(0.0),
        ..unit("quiet.service", "/quiet.service", 20)
    };
    panel.apply(Box::new(Message::Cgroups(Ok(CgroupReading {
        units: vec![busy, quiet],
        user_manager: true,
    }))));
    panel.cgroups.sort = SortKey::Name;
    panel
}

pub(super) fn render_at(panel: &mut TasksPanel, width: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, 20)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

#[test]
fn the_rows_say_how_fast_the_disk_and_the_network_move_now() {
    let mut panel = with_activity();

    let out = render_at(&mut panel, 200);

    assert!(out.contains("2.0 KiB/s"), "disk read: {out}");
    assert!(out.contains("5.0 MiB/s"), "disk write: {out}");
    assert!(out.contains("1.5 KiB/s"), "network in: {out}");
    assert!(out.contains("0 B/s"), "network out: {out}");
}

#[test]
fn i_leaves_out_what_does_nothing_and_says_so_and_another_i_shows_it_again() {
    let mut panel = with_activity();
    assert_eq!(shown(&panel), ["busy.service", "quiet.service"]);

    press(&mut panel, &[KeyCode::Char('i')]);

    assert_eq!(shown(&panel), ["busy.service"]);
    assert!(render_at(&mut panel, 200).contains("active only"));
    assert!(panel.help().contains("i: active"));

    press(&mut panel, &[KeyCode::Char('i')]);
    assert_eq!(shown(&panel), ["busy.service", "quiet.service"]);
    assert!(!render_at(&mut panel, 200).contains("active only"));
}

#[test]
fn turning_the_filter_on_goes_back_to_the_first_row() {
    let mut panel = with_activity();
    press(&mut panel, &[KeyCode::Char('j')]);
    assert_eq!(panel.cgroups.selected, 1);

    press(&mut panel, &[KeyCode::Char('i')]);

    assert_eq!(panel.cgroups.selected, 0);
}

#[test]
fn when_nothing_is_active_the_tree_says_so_and_how_to_see_everything() {
    let mut panel = TasksPanel::new();
    panel.handle_key(KeyCode::Char('c'), Focus::Work);
    panel.apply(Box::new(Message::Cgroups(Ok(CgroupReading {
        units: vec![UnitUsage {
            cpu_percent: Some(0.0),
            ..unit("quiet.service", "/quiet.service", 1)
        }],
        user_manager: true,
    }))));

    press(&mut panel, &[KeyCode::Char('i')]);

    let out = render_at(&mut panel, 200);
    assert!(
        out.contains("Nothing is active right now. Press i"),
        "{out}"
    );
}

#[test]
fn a_wide_terminal_shows_the_network_and_the_trend() {
    let out = render_at(&mut with_activity(), 160);

    for column in ["CPU 8 MIN", "IO READ/s", "IO WRITE/s", "NET ↓", "NET ↑"] {
        assert!(out.contains(column), "{column} missing in {out}");
    }
}

#[test]
fn a_medium_terminal_drops_the_network_first() {
    let out = render_at(&mut with_activity(), 120);

    assert!(
        out.contains("CPU 8 MIN") && out.contains("IO READ/s"),
        "{out}"
    );
    assert!(!out.contains("NET ↓") && !out.contains("NET ↑"), "{out}");
}

#[test]
fn a_narrow_terminal_drops_the_trend_too_and_keeps_the_numbers_that_matter() {
    let out = render_at(&mut with_activity(), 90);

    assert!(
        !out.contains("CPU 8 MIN") && !out.contains("NET ↓"),
        "{out}"
    );
    for column in ["CPU", "MEMORY", "LIMIT", "TASKS", "IO READ/s"] {
        assert!(out.contains(column), "{column} missing in {out}");
    }
}

#[test]
fn s_goes_through_the_disk_and_the_network_on_its_way() {
    let mut panel = with_activity();
    panel.cgroups.sort = SortKey::Cpu;

    let mut seen = vec![];
    for _ in 0..SortKey::ALL.len() {
        press(&mut panel, &[KeyCode::Char('s')]);
        seen.push(panel.cgroups.sort);
    }

    assert!(
        seen.contains(&SortKey::Io) && seen.contains(&SortKey::Net),
        "{seen:?}"
    );
    assert_eq!(
        seen.last(),
        Some(&SortKey::Cpu),
        "a full turn is back where it began"
    );
}

#[test]
fn the_tree_sorted_by_the_network_puts_the_unit_that_talks_first() {
    let mut panel = with_activity();
    panel.cgroups.sort = SortKey::Net;

    assert_eq!(shown(&panel), ["busy.service", "quiet.service"]);
    assert!(render_at(&mut panel, 200).contains("Sorted by: network"));
}
