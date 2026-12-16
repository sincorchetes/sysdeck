use super::*;
use crate::{
    btrfs::{
        model::Snapshot,
        storage::tests::{SDA1, world},
    },
    job::tests::Fake,
};
use sysdeck_panel::Focus;

fn panel_over(snapshot: Snapshot) -> BtrfsPanel {
    let mut panel = BtrfsPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(snapshot.clone())]));
    panel.status = Load::Ready(snapshot);
    panel
}

/// The panel at line `line`: 0 the filesystem, 1 `home`, 2 `snap`.
fn at(snapshot: Snapshot, line: usize) -> BtrfsPanel {
    let mut panel = panel_over(snapshot);
    (0..line).for_each(|_| press(&mut panel, KeyCode::Char('j')));
    panel
}

fn press(panel: &mut BtrfsPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn key(panel: &mut BtrfsPanel, c: char) {
    press(panel, KeyCode::Char(c));
}

fn type_in(panel: &mut BtrfsPanel, text: &str) {
    text.chars().for_each(|c| key(panel, c));
}

fn sent(panel: &mut BtrfsPanel) -> Vec<Action> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

#[test]
fn the_tab_is_named_and_starts_its_job_once() {
    let mut panel = BtrfsPanel::new();
    assert_eq!(
        (panel.id(), panel.title().as_ref(), panel.icon()),
        ("btrfs", "Btrfs", "\u{f1c0}")
    );
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.help().contains("n: new") && !panel.shortcuts().is_empty());
}

#[test]
fn keys_that_are_not_for_the_work_area_do_nothing() {
    let mut panel = at(world("/mnt/a"), 0);
    assert!(
        panel
            .handle_key(KeyCode::Char('l'), Focus::Sidebar)
            .is_empty()
    );
    assert!(!panel.captures_text());
}

#[test]
fn the_cursor_goes_down_the_list_and_stays_on_its_line() {
    let mut panel = at(world("/mnt/a"), 0);
    for expected in [1, 2, 2] {
        press(&mut panel, KeyCode::Down);
        assert_eq!(panel.cursor(), expected);
    }
    press(&mut panel, KeyCode::Up);
    key(&mut panel, 'k');
    assert_eq!(panel.cursor(), 0);
    panel.status = Load::Ready(Snapshot::default());
    key(&mut panel, 'j');
    "avrlpx".chars().for_each(|c| key(&mut panel, c));
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
}

#[test]
fn a_subvolume_is_made_in_a_mounted_filesystem_only() {
    let mut panel = at(world("/mnt/a"), 0);
    key(&mut panel, 'v');
    assert!(panel.captures_text());
    type_in(&mut panel, "work");
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::CreateSubvolume { name, .. }] if name == "work")
    );
    assert_eq!(panel.pending, 1);

    let mut unmounted = world("/mnt/a");
    unmounted.filesystems[0].mounts.clear();
    let mut panel = at(unmounted, 0);
    for c in ['v', 'a', 'r'] {
        key(&mut panel, c);
        assert!(!panel.captures_text() && panel.notice.is_some());
    }
}

#[test]
fn a_free_disk_is_added_and_a_member_taken_out() {
    let mut panel = at(world("/mnt/a"), 0);
    key(&mut panel, 'a');
    press(&mut panel, KeyCode::Enter);
    assert!(matches!(
        sent(&mut panel).as_slice(),
        [Action::AddDevice { .. }]
    ));
    key(&mut panel, 'r');
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::RemoveDevice { block, .. }] if block == SDA1)
    );
}

#[test]
fn the_only_device_of_a_filesystem_is_not_taken_out() {
    let mut snapshot = world("/mnt/a");
    snapshot.filesystems[0].members.truncate(1);
    let mut panel = at(snapshot, 0);
    key(&mut panel, 'r');
    assert!(!panel.captures_text() && panel.notice.is_some());
}

#[test]
fn with_no_free_disk_there_is_nothing_to_add_or_make() {
    let mut snapshot = world("/mnt/a");
    snapshot.blocks = crate::blocks::Blocks::default();
    let mut panel = at(snapshot, 0);
    for c in ['a', 'n'] {
        key(&mut panel, c);
        assert!(!panel.captures_text() && panel.notice.is_some());
    }
}

#[test]
fn a_label_is_changed_only_while_the_filesystem_is_not_mounted() {
    let mut mounted = at(world("/mnt/a"), 0);
    key(&mut mounted, 'l');
    assert!(!mounted.captures_text() && mounted.notice.is_some());
    let mut unmounted = world("/mnt/a");
    unmounted.filesystems[0].mounts.clear();
    let mut panel = at(unmounted, 0);
    key(&mut panel, 'l');
    type_in(&mut panel, "2");
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::SetLabel { label, .. }] if label == "a2")
    );
}

#[test]
fn a_snapshot_is_made_of_the_subvolume_under_the_cursor() {
    let mut panel = at(world("/mnt/a"), 1);
    key(&mut panel, 'p');
    type_in(&mut panel, "copy");
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::Snapshot { source, dest, .. }] if source.id == 256 && dest == "copy")
    );
    key(&mut panel, 'l');
    assert!(!panel.captures_text(), "a label is for a filesystem");
}

#[test]
fn a_subvolume_is_removed_only_after_typing_its_place() {
    let mut panel = at(world("/mnt/a"), 2);
    key(&mut panel, 'x');
    assert!(panel.captures_text());
    type_in(&mut panel, "nope");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty() && panel.notice.is_some());

    key(&mut panel, 'x');
    type_in(&mut panel, "snap");
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::RemoveSubvolume { subvolume, .. }] if subvolume.path == "snap")
    );
}

#[test]
fn a_new_filesystem_is_confirmed_by_typing_its_label() {
    let mut panel = at(world("/mnt/a"), 0);
    key(&mut panel, 'n');
    type_in(&mut panel, "fresh");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Enter);
    assert!(panel.confirm.is_some());
    type_in(&mut panel, "fresh");
    press(&mut panel, KeyCode::Enter);
    assert!(
        matches!(sent(&mut panel).as_slice(), [Action::CreateFilesystem { label, .. }] if label == "fresh")
    );
}

#[test]
fn a_full_queue_says_so_and_the_answers_are_told() {
    let mut panel = at(world("/mnt/a"), 0);
    for _ in 0..QUEUED {
        assert!(panel.send(Action::SetLabel {
            fs: "f".into(),
            guard: crate::btrfs::storage::tests::guard(),
            label: "x".into()
        }));
    }
    assert!(!panel.send(Action::SetLabel {
        fs: "f".into(),
        guard: crate::btrfs::storage::tests::guard(),
        label: "x".into()
    }));
    assert!(panel.notice.is_some());
    panel.apply(Box::new(Message::<Snapshot>::Done(Ok(()))));
    assert_eq!((panel.pending, panel.info.is_some()), (QUEUED - 1, true));
    panel.apply(Box::new(Message::<Snapshot>::Done(Err(Trouble::Other(
        "boom".into(),
    )))));
    assert_eq!(panel.notice.as_deref(), Some("boom"));
    panel.apply(Box::new(Message::<Snapshot>::State(Err(
        Trouble::NoService,
    ))));
    assert!(matches!(panel.status, Load::Failed(Trouble::NoService)));
    panel.apply(Box::new(7_u8));
}

#[test]
fn what_a_trouble_says() {
    assert_eq!(words(&Trouble::Other("x".into())), "x");
    assert!(words(&Trouble::NoService).contains("UDisks2"));
}

#[test]
fn the_panel_shows_its_form_and_its_question_over_the_list() {
    use ratatui::{Terminal, backend::TestBackend};
    let text = |panel: &mut BtrfsPanel| {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
        terminal.draw(|f| panel.draw(f, f.area())).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect::<String>()
    };
    let mut panel = at(world("/mnt/a"), 0);
    assert!(text(&mut panel).contains("mounted at /mnt/a"));
    key(&mut panel, 'v');
    assert!(text(&mut panel).contains("New subvolume"));
    press(&mut panel, KeyCode::Esc);
    let mut panel = at(world("/mnt/a"), 2);
    key(&mut panel, 'x');
    assert!(text(&mut panel).contains("snap"));
}
