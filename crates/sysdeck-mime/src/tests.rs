//! The panel end to end: keys, jobs on a disk, and the files that come out.

use crossterm::event::KeyCode;
use sysdeck_panel::PanelView;
use sysdeck_testutil::assert_same_keys;

use crate::{
    fixtures::{TestDir, opened, press, settle},
    panel::MimePanel,
};

const LIST: &str = "config/mimeapps.list";

fn jobs(panel: &mut MimePanel, codes: &[KeyCode]) -> Vec<sysdeck_panel::Job> {
    codes
        .iter()
        .flat_map(|code| panel.handle_key(*code, sysdeck_panel::Focus::Work))
        .collect()
}

#[test]
fn the_panel_is_titled_in_both_languages() {
    let panel = super::panel();
    assert_eq!(panel.id(), super::ID);
    assert_eq!(rust_i18n::t!("title", locale = "en-US"), "MIME types");
    assert_eq!(rust_i18n::t!("title", locale = "es-ES"), "Tipos MIME");
}

#[test]
fn the_catalogs_have_the_same_keys() {
    assert_same_keys(
        include_str!("../locales/en-US.yml"),
        include_str!("../locales/es-ES.yml"),
    );
}

#[tokio::test]
async fn choosing_a_default_writes_it_and_the_list_shows_it() {
    rust_i18n::set_locale("en-US");
    let dir = TestDir::new();
    let mut panel = opened(dir.dirs()).await;
    assert_eq!(panel.visible.len(), 3);
    press(&mut panel, &[KeyCode::Down]);
    assert_eq!(panel.current().unwrap().name, "text/html");
    let none = jobs(&mut panel, &[KeyCode::Enter, KeyCode::Down]);
    assert!(none.is_empty());
    let ask = jobs(&mut panel, &[KeyCode::Enter]);
    assert_eq!(ask.len(), 1);
    settle(&mut panel, ask).await;
    assert_eq!(
        dir.read(LIST),
        "[Default Applications]\ntext/html=editor.desktop;\n"
    );
    let row = panel.current().unwrap();
    assert_eq!(
        (row.name.as_str(), row.default.as_deref(), row.explicit),
        ("text/html", Some("Editor"), true)
    );
    assert!(panel.notice.as_ref().unwrap().1);
}

#[tokio::test]
async fn unsetting_adding_and_removing_each_write_their_own_line() {
    let dir = TestDir::new();
    dir.write(LIST, "[Default Applications]\ntext/html=editor.desktop;\n");
    let mut panel = opened(dir.dirs()).await;
    press(&mut panel, &[KeyCode::End, KeyCode::Up]);
    assert_eq!(panel.current().unwrap().name, "text/html");
    let unset = jobs(&mut panel, &[KeyCode::Char('x')]);
    settle(&mut panel, unset).await;
    assert!(!dir.read(LIST).contains("editor.desktop"));
    let remove = jobs(&mut panel, &[KeyCode::Char('d'), KeyCode::Enter]);
    settle(&mut panel, remove).await;
    assert!(
        dir.read(LIST)
            .contains("[Removed Associations]\ntext/html=browser.desktop;")
    );
    let add = jobs(
        &mut panel,
        &[KeyCode::Char('a'), KeyCode::Down, KeyCode::Enter],
    );
    settle(&mut panel, add).await;
    assert!(
        dir.read(LIST)
            .contains("[Added Associations]\ntext/html=editor.desktop;")
    );
}

#[tokio::test]
async fn a_file_changed_meanwhile_is_kept_and_the_user_is_told() {
    rust_i18n::set_locale("en-US");
    let dir = TestDir::new();
    let mut panel = opened(dir.dirs()).await;
    press(&mut panel, &[KeyCode::End]);
    let theirs = "[Default Applications]\ntext/plain=browser.desktop;\n";
    dir.write(LIST, theirs);
    let ask = jobs(&mut panel, &[KeyCode::Enter, KeyCode::Enter]);
    settle(&mut panel, ask).await;
    assert_eq!(dir.read(LIST), theirs);
    let (said, ok) = panel.notice.clone().unwrap();
    assert!(said.contains("changed by someone else") && !ok);
    assert_eq!(panel.current().unwrap().default.as_deref(), Some("Browser"));
}

#[tokio::test]
async fn reload_reads_what_changed_outside() {
    let dir = TestDir::new();
    let mut panel = opened(dir.dirs()).await;
    dir.write(LIST, "[Default Applications]\nimage/png=viewer.desktop;\n");
    let again = jobs(&mut panel, &[KeyCode::Char('r')]);
    settle(&mut panel, again).await;
    assert!(panel.loaded().unwrap().rows[0].explicit);
}

#[tokio::test]
async fn a_user_file_that_cannot_be_used_is_shown_with_its_path_and_never_written() {
    rust_i18n::set_locale("en-US");
    let dir = TestDir::new();
    dir.dirs();
    let bad = "[Default Applications]\n\0\n";
    dir.write(LIST, bad);
    let mut panel = opened(dir.layout()).await;
    assert!(panel.loaded().is_none());
    let said = panel.now.as_ref().unwrap().as_ref().unwrap_err();
    assert!(said.path.ends_with("config/mimeapps.list"));
    assert_eq!(
        jobs(&mut panel, &[KeyCode::Enter, KeyCode::Char('x')]).len(),
        0
    );
    assert_eq!(dir.read(LIST), bad);
}
