use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::zfs::model::{Action, tests::world};

fn screen(panel: &mut ZfsPanel, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn ready(snapshot: Snapshot) -> ZfsPanel {
    let mut panel = ZfsPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn each_state_before_the_list_is_said() {
    let mut panel = ZfsPanel::new();
    assert!(screen(&mut panel, 90, 3).contains("Looking for ZFS"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 90, 3).contains("Looking for ZFS"));
    panel.status = Load::Failed(Trouble::Other("boom".into()));
    assert!(screen(&mut panel, 90, 3).contains("could not be read: boom"));
    panel.status = Load::Failed(Trouble::NoService);
    assert!(screen(&mut panel, 90, 3).contains("sysdeck-zfsd"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 90, 3).contains("No ZFS pools"));
}

#[test]
fn the_pools_datasets_and_snapshots_are_listed_in_their_order() {
    let mut panel = ready(world());
    let text = screen(&mut panel, 110, 10);
    for needle in [
        "tank",
        "ONLINE · none requested",
        "  tank/home/me",
        "    @b",
        "snapshot",
        "scrub in progress",
        "\u{25b8}",
    ] {
        assert!(text.contains(needle), "{needle}\n{text}");
    }
    let (home, me) = (
        text.find("  tank/home ").unwrap(),
        text.find("  tank/home/me").unwrap(),
    );
    assert!(home < me);
}

#[test]
fn a_pool_that_is_not_online_is_not_drawn_as_well_and_one_with_no_scan_says_its_health() {
    let mut sick = world();
    sick.listing.pools[0].health = "DEGRADED".into();
    sick.listing.pools[0].scan = String::new();
    let text = screen(&mut ready(sick), 110, 4);
    assert!(text.contains("DEGRADED") && !text.contains("DEGRADED ·"));
}

#[test]
fn the_footer_says_a_question_a_notice_what_was_done_or_that_it_works() {
    let mut panel = ready(world());
    assert!(!screen(&mut panel, 100, 12).contains("Working"));
    panel.pending = 1;
    assert!(screen(&mut panel, 100, 12).contains("Working"));
    panel.info = Some("all done".into());
    assert!(screen(&mut panel, 100, 12).contains("all done"));
    panel.notice = Some("it failed".into());
    assert!(screen(&mut panel, 100, 12).contains("it failed"));
    panel.confirm = Some(Confirm::yes("Sure?".into(), Action::Refresh));
    assert!(screen(&mut panel, 100, 12).contains("Sure?"));
}

#[test]
fn an_encrypted_dataset_says_so_and_a_locked_one_how_to_open_it() {
    let text = screen(&mut ready(world()), 130, 10);
    let line = |name: &str| {
        text.lines()
            .find(|l| l.contains(name))
            .unwrap_or_default()
            .to_owned()
    };
    assert!(line("  tank/home ").contains("encrypted") && !line("  tank/home ").contains("locked"));
    assert!(line("  tank/home/me").contains("locked (l: load the key)"));
    assert!(!line("  backup").contains("encrypted"));
}

#[test]
fn only_the_line_under_the_cursor_is_marked() {
    let text = screen(&mut ready(world()), 130, 10);
    let marked: Vec<&str> = text.lines().filter(|l| l.contains('\u{25b8}')).collect();
    assert_eq!(marked.len(), 1, "{text}");
    assert!(
        marked[0].contains("tank") && marked[0].contains("ONLINE"),
        "{marked:?}"
    );
}

#[test]
fn the_columns_have_their_titles() {
    let text = screen(&mut ready(world()), 130, 10);
    let head = text.lines().next().unwrap();
    for title in ["Pool, dataset or snapshot", "Size", "Used", "State"] {
        assert!(head.contains(title), "{title}: {head}");
    }
}

/// The color of the first cell of `needle` on the screen.
fn color_of(panel: &mut ZfsPanel, needle: &str) -> Color {
    let mut terminal = Terminal::new(TestBackend::new(130, 10)).unwrap();
    terminal.draw(|f| draw(panel, f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    for y in 0..10 {
        let row: String = (0..130)
            .map(|x| buffer[(x, y)].symbol().to_string())
            .collect();
        if let Some(x) = row.find(needle) {
            return buffer[(u16::try_from(x).unwrap(), y)].fg;
        }
    }
    panic!("{needle} is not on the screen");
}

#[test]
fn a_pool_that_is_online_is_good_and_one_that_is_not_is_bad() {
    assert_eq!(color_of(&mut ready(world()), "ONLINE"), palette::good());
    let mut sick = world();
    sick.listing.pools[0].health = "DEGRADED".into();
    assert_eq!(color_of(&mut ready(sick), "DEGRADED"), palette::bad());
}

#[test]
fn a_dataset_with_a_path_says_if_it_is_mounted_and_one_without_does_not() {
    let mut snapshot = world();
    for set in &mut snapshot.listing.datasets {
        match set.name.as_str() {
            "tank/home" => (set.mountpoint, set.mounted) = ("/home".into(), true),
            "tank/home/me" => (set.mountpoint, set.mounted) = ("/home/me".into(), false),
            _ => {}
        }
    }
    let text = screen(&mut ready(snapshot), 130, 10);
    let line = |name: &str| {
        text.lines()
            .find(|l| l.contains(name))
            .unwrap_or_default()
            .to_owned()
    };
    assert!(
        line("  tank/home ").contains("· mounted") && !line("  tank/home ").contains("not mounted")
    );
    assert!(line("  tank/home/me").contains("not mounted"));
    assert!(!line("  backup").contains("mounted"));
}

#[test]
fn the_footer_says_when_the_list_is_not_all_there_is() {
    let mut whole = ready(world());
    assert_eq!(footer(&whole).0, "");
    let mut cut = world();
    cut.listing.left_out = 7;
    let mut panel = ready(cut);
    let (text, _) = footer(&panel);
    assert!(
        text.starts_with("7 pools, datasets or snapshots are not shown"),
        "{text}"
    );
    assert!(screen(&mut panel, 160, 12).contains("are not shown"));
    assert!(!screen(&mut whole, 160, 12).contains("are not shown"));
}
