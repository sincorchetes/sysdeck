use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{PanelView, palette};

use super::{
    BackupsPanel,
    tests::{begin, entry, fake, key, opened, pump, screen, snapshot},
};
use crate::{
    fake::{ended, listing},
    model::{Delivered, JobState, Kind},
};

async fn in_a_long_folder() -> BackupsPanel {
    let fake = fake();
    let rows = (0..30)
        .map(|n| entry(Kind::File, &format!("file{n:02}"), "id"))
        .collect();
    fake.trees
        .lock()
        .unwrap()
        .insert("/".into(), Ok(listing(rows)));
    let mut panel = opened(&fake).await;
    key(&mut panel, KeyCode::Enter).await;
    panel
}

#[tokio::test(start_paused = true)]
async fn the_cursor_moves_by_one_by_a_page_and_to_the_ends() {
    let mut panel = in_a_long_folder().await;
    for (code, row) in [
        (KeyCode::Down, 1),
        (KeyCode::Char('j'), 2),
        (KeyCode::Up, 1),
        (KeyCode::Char('k'), 0),
        (KeyCode::PageDown, 10),
        (KeyCode::PageDown, 20),
        (KeyCode::PageUp, 10),
        (KeyCode::End, 29),
        (KeyCode::Home, 0),
    ] {
        key(&mut panel, code).await;
        assert_eq!(panel.browser.cursor, row, "{code:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_row_under_the_cursor_is_the_marked_one() {
    let mut panel = in_a_long_folder().await;
    key(&mut panel, KeyCode::Down).await;
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(100, 10)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    // The first line is the way, the rows begin under it.
    let marked = |row: u16| buffer[(20, row)].bg == palette::surface();
    assert!(!marked(1) && marked(2) && !marked(3));
}

#[tokio::test(start_paused = true)]
async fn an_empty_list_and_an_empty_folder_say_so() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    *fake.snapshots.lock().unwrap() = Ok(listing(vec![]));
    key(&mut panel, KeyCode::F(5)).await;
    assert!(screen(&mut panel).contains("no snapshots in the repository"));
    *fake.snapshots.lock().unwrap() = Ok(listing(vec![snapshot()]));
    fake.trees
        .lock()
        .unwrap()
        .insert("/".into(), Ok(listing(vec![])));
    key(&mut panel, KeyCode::F(5)).await;
    key(&mut panel, KeyCode::Enter).await;
    assert!(screen(&mut panel).contains("This folder is empty"));
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_counts_its_folders_and_only_a_file_shows_a_size() {
    let fake = fake();
    let mut two = snapshot();
    two.paths = 2;
    *fake.snapshots.lock().unwrap() = Ok(listing(vec![snapshot(), two]));
    let mut folder = entry(Kind::Folder, "dir", "d");
    folder.size = 5000;
    fake.trees.lock().unwrap().insert(
        "/".into(),
        Ok(listing(vec![folder, entry(Kind::File, "f", "i")])),
    );
    let mut panel = opened(&fake).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("(1 folder)") || seen.contains("1 folder"),
        "{seen}"
    );
    assert!(seen.contains("2 folders"), "{seen}");
    key(&mut panel, KeyCode::Enter).await;
    let seen = screen(&mut panel);
    assert!(
        seen.contains("2.0 KiB") && !seen.contains("4.9 KiB"),
        "{seen}"
    );
}

#[tokio::test(start_paused = true)]
async fn nothing_is_said_left_out_when_nothing_is() {
    let fake = fake();
    let mut panel = opened(&fake).await;
    assert!(!screen(&mut panel).contains("listed"));
    key(&mut panel, KeyCode::Enter).await;
    assert!(!screen(&mut panel).contains("not listed"));
    key(&mut panel, KeyCode::Down).await;
    key(&mut panel, KeyCode::Char('r')).await;
    fake.say(vec![Ok(ended(JobState::Done(Delivered::default())))]);
    let mut rx = begin(&mut panel);
    pump(&mut panel, &mut rx, 2).await;
    assert!(
        !screen(&mut panel).contains("left out"),
        "nothing was adjusted"
    );
}

#[tokio::test(start_paused = true)]
async fn the_panel_has_its_name_its_icon_its_help_and_its_keys() {
    let panel = BackupsPanel::new(fake());
    assert_eq!(panel.title(), "Restore");
    assert_eq!(panel.icon(), "\u{f187}");
    assert!(panel.help().contains("r: restore"));
    let keys = panel.shortcuts();
    assert_eq!(keys.len(), 1);
}
