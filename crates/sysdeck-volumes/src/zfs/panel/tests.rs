use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::zfs::Request;
use sysdeck_panel::Focus;

use super::*;
use crate::{job::tests::Fake, zfs::model::tests::world};

fn panel_over(snapshot: Snapshot) -> ZfsPanel {
    let mut panel = ZfsPanel::with(Fake::<Snapshot, Action>::new(vec![Ok(snapshot.clone())]));
    panel.status = Load::Ready(snapshot);
    panel
}

/// The panel at line `line` of the world: 0 `tank`, 1 its root dataset, 2 `tank/home`, 3 its
/// snapshot, 4 `tank/home/me`, 5 its snapshot, 6 `backup` (scrubbing), 7 its root dataset.
fn at(line: usize) -> ZfsPanel {
    let mut panel = panel_over(world());
    (0..line).for_each(|_| press(&mut panel, KeyCode::Char('j')));
    panel
}

fn press(panel: &mut ZfsPanel, code: KeyCode) {
    assert!(panel.handle_key(code, Focus::Work).is_empty());
}

fn key(panel: &mut ZfsPanel, c: char) {
    press(panel, KeyCode::Char(c));
}

fn type_in(panel: &mut ZfsPanel, text: &str) {
    text.chars().for_each(|c| key(panel, c));
}

fn sent(panel: &mut ZfsPanel) -> Vec<Action> {
    let rx = panel.waiting.as_mut().expect("the job was not started");
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn run(fields: &[&str]) -> Action {
    Action::Run(Request::from_fields(fields).unwrap())
}

#[test]
fn the_tab_is_named_and_starts_its_job_once() {
    let mut panel = ZfsPanel::new();
    assert_eq!(
        (panel.id(), panel.title().as_ref(), panel.icon()),
        ("zfs", "ZFS", "\u{f1c0}")
    );
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert_eq!(panel.status, Load::Loading);
    assert!(panel.help().contains("n: new pool") && !panel.shortcuts().is_empty());
}

#[test]
fn keys_that_are_not_for_the_work_area_do_nothing() {
    let mut panel = at(0);
    assert!(
        panel
            .handle_key(KeyCode::Char('s'), Focus::Sidebar)
            .is_empty()
    );
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
}

#[test]
fn the_cursor_goes_down_the_list_and_stays_on_its_line() {
    let mut panel = at(0);
    for expected in [1, 2, 3, 4, 5, 6, 7, 7] {
        press(&mut panel, KeyCode::Down);
        assert_eq!(panel.cursor(), expected);
    }
    key(&mut panel, 'k');
    press(&mut panel, KeyCode::Up);
    assert_eq!(panel.cursor(), 5);
    panel.status = Load::Ready(Snapshot::default());
    key(&mut panel, 'j');
    "sedtpx".chars().for_each(|c| key(&mut panel, c));
    assert!(sent(&mut panel).is_empty() && !panel.captures_text());
}

#[test]
fn a_scrub_is_started_or_stopped_by_what_the_pool_is_doing() {
    let mut panel = at(0);
    key(&mut panel, 's');
    assert_eq!(sent(&mut panel), [run(&["scrub", "tank", "1"])]);
    let mut panel = at(6);
    key(&mut panel, 's');
    assert_eq!(sent(&mut panel), [run(&["scrub-stop", "backup", "1"])]);
    assert_eq!(panel.pending, 1);
}

#[test]
fn a_pool_is_exported_after_a_yes() {
    let mut panel = at(0);
    key(&mut panel, 'e');
    assert!(panel.confirm.is_some());
    key(&mut panel, 'n');
    assert!(panel.confirm.is_none() && sent(&mut panel).is_empty());
    key(&mut panel, 'e');
    key(&mut panel, 'y');
    assert_eq!(sent(&mut panel), [run(&["export", "tank", "1"])]);
}

#[test]
fn a_dataset_is_made_inside_a_pool_or_a_dataset() {
    let mut panel = at(0);
    key(&mut panel, 'd');
    type_in(&mut panel, "data");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(sent(&mut panel), [run(&["create-dataset", "tank/data"])]);
    let mut panel = at(2);
    key(&mut panel, 'd');
    type_in(&mut panel, "a/b");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["create-dataset", "tank/home/a/b"])]
    );
    key(&mut panel, 'd');
    type_in(&mut panel, "-x");
    press(&mut panel, KeyCode::Enter);
    assert!(
        panel.captures_text() && sent(&mut panel).is_empty(),
        "a bad name keeps the box open"
    );
}

#[test]
fn a_snapshot_is_made_of_the_dataset_under_the_cursor() {
    let mut panel = at(2);
    key(&mut panel, 't');
    type_in(&mut panel, "mon");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["snapshot", "tank/home", "2", "mon"])]
    );
    let mut panel = at(0);
    key(&mut panel, 't');
    assert!(!panel.captures_text(), "a pool is not a dataset");
}

#[test]
fn a_property_is_changed_to_a_value_it_takes() {
    let mut panel = at(2);
    key(&mut panel, 'p');
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "zzz");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text() && sent(&mut panel).is_empty());
    (0..3).for_each(|_| press(&mut panel, KeyCode::Backspace));
    type_in(&mut panel, "lz4");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["set", "tank/home", "2", "compression", "lz4"])]
    );
}

#[test]
fn a_dataset_or_a_snapshot_is_destroyed_only_after_typing_its_name() {
    let mut panel = at(2);
    key(&mut panel, 'x');
    type_in(&mut panel, "nope");
    press(&mut panel, KeyCode::Enter);
    assert!(sent(&mut panel).is_empty() && panel.notice.is_some());
    key(&mut panel, 'x');
    type_in(&mut panel, "tank/home");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["destroy-dataset", "tank/home", "2"])]
    );
    let mut panel = at(3);
    key(&mut panel, 'x');
    type_in(&mut panel, "tank/home@a");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["destroy-snapshot", "tank/home@a", "3"])]
    );
}

#[test]
fn the_root_dataset_of_a_pool_is_never_asked_to_be_destroyed() {
    let mut panel = at(1);
    key(&mut panel, 'x');
    assert!(panel.confirm.is_none() && panel.notice.is_some());
}

#[test]
fn a_pool_is_made_of_free_disks_and_confirmed_by_typing_its_name() {
    let mut panel = at(0);
    key(&mut panel, 'n');
    type_in(&mut panel, "new");
    press(&mut panel, KeyCode::Tab);
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Enter);
    assert!(panel.confirm.is_some() && panel.form.is_none());
    type_in(&mut panel, "new");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["create-pool", "new", "stripe", "/dev/sdc"])]
    );
}

#[test]
fn with_no_free_disk_there_is_no_pool_to_make() {
    let mut snapshot = world();
    snapshot.blocks = crate::blocks::Blocks::default();
    let mut panel = panel_over(snapshot);
    key(&mut panel, 'n');
    assert!(!panel.captures_text() && panel.notice.is_some());
}

#[test]
fn reading_again_is_a_command_of_its_own() {
    let mut panel = at(0);
    key(&mut panel, 'r');
    assert_eq!(sent(&mut panel), [Action::Refresh]);
}

#[test]
fn a_full_queue_says_so_and_the_answers_are_told() {
    let mut panel = at(0);
    for _ in 0..QUEUED {
        assert!(panel.send(Action::Refresh));
    }
    assert!(!panel.send(Action::Refresh) && panel.notice.is_some());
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
    assert_eq!(words(&Trouble::Other("x".into())), "x");
    assert!(words(&Trouble::NoService).contains("sysdeck-zfsd"));
}

#[test]
fn the_panel_shows_its_form_and_its_question_over_the_list() {
    let text = |panel: &mut ZfsPanel| {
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
    let mut panel = at(0);
    assert!(text(&mut panel).contains("tank"));
    key(&mut panel, 'd');
    assert!(text(&mut panel).contains("New dataset in tank"));
    press(&mut panel, KeyCode::Esc);
    let mut panel = at(2);
    key(&mut panel, 'x');
    assert!(text(&mut panel).contains("Type tank/home"));
}

const SECRET: &str = "correct horse battery";

#[test]
fn the_key_of_a_locked_dataset_is_loaded_with_its_passphrase() {
    let mut panel = at(4);
    key(&mut panel, 'l');
    assert!(panel.captures_text());
    type_in(&mut panel, SECRET);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["load-key", "tank/home/me", "2", SECRET])]
    );
}

#[test]
fn a_key_is_not_loaded_into_what_is_not_locked() {
    for line in [0, 1, 2] {
        let mut panel = at(line);
        key(&mut panel, 'l');
        assert!(!panel.captures_text(), "line {line}");
    }
}

#[test]
fn a_key_is_unloaded_after_a_yes_and_only_from_an_encrypted_dataset() {
    let mut panel = at(2);
    key(&mut panel, 'u');
    key(&mut panel, 'y');
    assert_eq!(sent(&mut panel), [run(&["unload-key", "tank/home", "2"])]);
    let mut plain = at(1);
    key(&mut plain, 'u');
    assert!(plain.confirm.is_none() && sent(&mut plain).is_empty());
}

#[test]
fn an_encrypted_dataset_is_made_with_a_passphrase_typed_twice() {
    let mut panel = at(0);
    key(&mut panel, 'd');
    type_in(&mut panel, "vault");
    press(&mut panel, KeyCode::Tab);
    key(&mut panel, ' ');
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, SECRET);
    press(&mut panel, KeyCode::Tab);
    type_in(&mut panel, "not the same");
    press(&mut panel, KeyCode::Enter);
    assert!(
        panel.captures_text() && sent(&mut panel).is_empty(),
        "the two differ"
    );
    (0..12).for_each(|_| press(&mut panel, KeyCode::Backspace));
    type_in(&mut panel, SECRET);
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [run(&["create-encrypted", "tank/vault", SECRET])]
    );
}

#[test]
fn m_asks_to_mount_what_is_not_mounted_from_any_line() {
    for line in [0, 2, 3] {
        let mut panel = at(line);
        key(&mut panel, 'm');
        assert_eq!(sent(&mut panel), [Action::MountAll], "line {line}");
    }
}
