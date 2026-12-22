use std::fs;

use sysdeck_core::config::Store;
use sysdeck_core::wallpaper::{Kind, Theme};

use super::*;

fn scratch(name: &str) -> Store {
    let dir = std::env::temp_dir().join(format!("sysdeck-wallpaper-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    Store::at(dir.join("config.toml"))
}

fn panel_with(store: Option<Store>) -> SettingsPanel {
    SettingsPanel::new(Setup {
        modules: vec![],
        config: Config::default(),
        store,
        problem: None,
    })
}

fn on(panel: &mut SettingsPanel, row: WallpaperRow) {
    panel.cursor = Row::all(0)
        .iter()
        .position(|r| *r == Row::Wallpaper(row))
        .unwrap();
}

fn press(panel: &mut SettingsPanel, code: KeyCode) -> Vec<Job> {
    panel.handle_key(code, Focus::Work)
}

fn type_text(panel: &mut SettingsPanel, text: &str) {
    for c in text.chars() {
        assert!(press(panel, KeyCode::Char(c)).is_empty());
    }
}

async fn finish(panel: &mut SettingsPanel, job: Job) {
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    job.into_future(tx).await;
    while let Ok(update) = rx.try_recv() {
        panel.apply(update.message);
    }
}

#[test]
fn the_rows_of_the_wallpaper_come_after_the_backups_rows_and_before_the_modules() {
    let rows = Row::all(2);
    let first = rows
        .iter()
        .position(|r| *r == Row::Wallpaper(WallpaperRow::Kind))
        .unwrap();
    assert_eq!(rows[first - 1], Row::BackupSuccess);
    assert_eq!(rows[first - 2], Row::BackupTrouble);
    assert_eq!(rows[first - 3], Row::PrintingTitles);
    assert_eq!(rows[first + 9], Row::Wallpaper(WallpaperRow::Image));
    assert_eq!(rows[first + 10], Row::Module(0));
    for (at, row) in rows.iter().enumerate().take(first + 10) {
        assert_eq!(row.line(), at);
        assert_eq!(Row::at_line(at, 2), Some(*row));
    }
}

#[tokio::test]
async fn the_kind_and_the_theme_go_round_and_are_written_for_the_service_to_follow() {
    let store = scratch("kind");
    let mut panel = panel_with(Some(store.clone()));
    on(&mut panel, WallpaperRow::Kind);
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    finish(&mut panel, job).await;
    assert_eq!(store.load().config.wallpaper.kind(), Kind::Gradient);
    on(&mut panel, WallpaperRow::Theme);
    let job = press(&mut panel, KeyCode::Char(' ')).remove(0);
    finish(&mut panel, job).await;
    let saved = store.load().config.wallpaper;
    assert_eq!((saved.kind(), saved.theme()), (Kind::Theme, Theme::Horizon));
    assert_eq!(panel.notice.clone().unwrap().0, "Saved");
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn the_path_of_a_picture_is_typed_saved_and_shows_the_picture() {
    let store = scratch("typed");
    let mut panel = panel_with(Some(store.clone()));
    on(&mut panel, WallpaperRow::Image);
    assert!(press(&mut panel, KeyCode::Enter).is_empty());
    assert!(panel.typing.is_some());
    assert!(panel.notice.clone().unwrap().0.contains("Esc"));
    // The keys of the list are letters here, and the cursor does not move.
    let cursor = panel.cursor;
    type_text(&mut panel, "/home/me/jk l.png");
    assert_eq!(panel.cursor, cursor);
    assert_eq!(panel.typing.as_ref().unwrap().text(), "/home/me/jk l.png");
    for _ in 0..5 {
        press(&mut panel, KeyCode::Backspace);
    }
    type_text(&mut panel, "a.png");
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    assert!(panel.typing.is_none());
    finish(&mut panel, job).await;
    let saved = store.load().config.wallpaper;
    assert_eq!(saved.image.as_deref(), Some("/home/me/jk a.png"));
    assert_eq!(saved.kind(), Kind::Image);
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[tokio::test]
async fn typing_again_starts_from_what_is_there_and_nothing_forgets_it() {
    let store = scratch("again");
    let mut panel = panel_with(Some(store.clone()));
    on(&mut panel, WallpaperRow::Image);
    press(&mut panel, KeyCode::Enter);
    type_text(&mut panel, "/p/a.png");
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    finish(&mut panel, job).await;
    press(&mut panel, KeyCode::Enter);
    assert_eq!(panel.typing.as_ref().unwrap().text(), "/p/a.png");
    for _ in 0..8 {
        press(&mut panel, KeyCode::Backspace);
    }
    let job = press(&mut panel, KeyCode::Enter).remove(0);
    finish(&mut panel, job).await;
    assert_eq!(store.load().config.wallpaper.image, None);
    let _ = fs::remove_dir_all(store.path().parent().unwrap());
}

#[test]
fn esc_leaves_the_path_as_it_was() {
    let mut panel = panel_with(None);
    on(&mut panel, WallpaperRow::Image);
    press(&mut panel, KeyCode::Enter);
    type_text(&mut panel, "/p/a.png");
    assert!(press(&mut panel, KeyCode::Esc).is_empty());
    assert!(panel.typing.is_none());
    assert_eq!(panel.config.wallpaper.image, None);
}

#[test]
fn what_is_not_a_path_is_refused_and_nothing_is_written() {
    let mut panel = panel_with(Some(scratch("refused")));
    on(&mut panel, WallpaperRow::Image);
    press(&mut panel, KeyCode::Enter);
    type_text(&mut panel, "relative/a.png");
    assert!(press(&mut panel, KeyCode::Enter).is_empty());
    let (text, good) = panel.notice.clone().unwrap();
    assert!(!good && text.contains("not a path"), "{text}");
    assert_eq!(panel.config.wallpaper.image, None);
    assert!(panel.typing.is_none());
}

#[test]
fn a_click_on_the_row_of_the_picture_starts_typing() {
    let mut panel = panel_with(None);
    panel.area = Rect::new(0, 0, 80, 60);
    let line = Row::Wallpaper(WallpaperRow::Image).line();
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: u16::try_from(line).unwrap(),
        modifiers: crossterm::event::KeyModifiers::NONE,
    };
    panel.handle_mouse(click);
    assert!(panel.typing.is_some());
}
