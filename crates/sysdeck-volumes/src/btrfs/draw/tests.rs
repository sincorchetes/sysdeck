use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::btrfs::storage::Action;
use crate::btrfs::storage::tests::world;

fn screen(panel: &mut BtrfsPanel, width: u16, height: u16) -> String {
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

fn ready(snapshot: Snapshot) -> BtrfsPanel {
    let mut panel = BtrfsPanel::new();
    panel.status = Load::Ready(snapshot);
    panel
}

#[test]
fn each_state_before_the_list_is_said() {
    let mut panel = BtrfsPanel::new();
    assert!(screen(&mut panel, 90, 3).contains("Looking for Btrfs"));
    panel.status = Load::Loading;
    assert!(screen(&mut panel, 90, 3).contains("Looking for Btrfs"));
    panel.status = Load::Failed(Trouble::Other("boom".into()));
    assert!(screen(&mut panel, 90, 3).contains("could not be read: boom"));
    panel.status = Load::Failed(Trouble::NoService);
    assert!(screen(&mut panel, 90, 3).contains("UDisks2"));
    panel.status = Load::Ready(Snapshot::default());
    assert!(screen(&mut panel, 120, 3).contains("No Btrfs filesystems"));
}

#[test]
fn the_filesystems_and_their_subvolumes_are_listed() {
    let mut panel = ready(world("/mnt/a"));
    let text = screen(&mut panel, 100, 6);
    for needle in [
        "a (2 devices)",
        "mounted at /mnt/a",
        "  home",
        "  snap",
        "#256",
        "\u{25b8}",
    ] {
        assert!(text.contains(needle), "{needle}\n{text}");
    }
    let mut unmounted = world("/mnt/a");
    unmounted.filesystems[0].mounts.clear();
    unmounted.filesystems[0].label.clear();
    assert!(screen(&mut ready(unmounted), 100, 6).contains("not mounted"));
}

#[test]
fn the_footer_says_a_question_a_notice_what_was_done_or_that_it_works() {
    let mut panel = ready(world("/mnt/a"));
    assert!(!screen(&mut panel, 100, 5).contains("Working"));
    panel.pending = 1;
    assert!(screen(&mut panel, 100, 5).contains("Working"));
    panel.info = Some("all done".into());
    assert!(screen(&mut panel, 100, 5).contains("all done"));
    panel.notice = Some("it failed".into());
    assert!(screen(&mut panel, 100, 5).contains("it failed"));
    panel.confirm = Some(Confirm::yes(
        "Sure?".into(),
        Action::SetLabel {
            fs: "f".into(),
            guard: crate::btrfs::storage::tests::guard(),
            label: "x".into(),
        },
    ));
    assert!(screen(&mut panel, 100, 5).contains("Sure?"));
}

#[test]
fn text_is_cut_or_padded_to_its_column() {
    assert_eq!(fit("ab", 4), "ab  ");
    assert_eq!(fit("abcdef", 4), "ab\u{2026} ");
    assert_eq!(fit("abcd", 4), "ab\u{2026} ");
}
