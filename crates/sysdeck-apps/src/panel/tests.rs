use std::sync::Arc;

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::favorite_app::FavoriteApp;
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{DesktopApp, RunningUnit, Snapshot},
};

pub(super) fn snapshot() -> Snapshot {
    Snapshot {
        running: vec![RunningUnit {
            unit: "app-sysdeck-firefox-1.service".into(),
            description: "Firefox".into(),
            active_state: "active".into(),
            sub_state: "running".into(),
        }],
        custom_favorites: vec![FavoriteApp {
            name: "Btop".into(),
            program: "btop".into(),
            args: vec!["--utf-force".into()],
            terminal: true,
        }],
        pinned_ids: vec![],
        app_gpu: Default::default(),
        catalog: vec![DesktopApp {
            desktop_id: "org.mozilla.firefox.desktop".into(),
            name: "Firefox".into(),
            summary: "Web Browser".into(),
            program: "firefox".into(),
            args: vec!["--new-window".into()],
            terminal: false,
            categories: "Network".into(),
        }],
    }
}

fn panel() -> AppsPanel {
    let mut p = AppsPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot()))));
    p
}

pub(super) fn press(p: &mut AppsPanel, c: char) {
    p.handle_key(KeyCode::Char(c), Focus::Work);
}

pub(super) fn key(p: &mut AppsPanel, code: KeyCode) {
    p.handle_key(code, Focus::Work);
}

fn type_in(p: &mut AppsPanel, text: &str) {
    text.chars().for_each(|c| press(p, c));
}

pub(super) fn sent(p: &mut AppsPanel) -> Vec<Request> {
    std::iter::from_fn(|| p.waiting.as_mut()?.try_recv().ok()).collect()
}

pub(super) fn screen(p: &mut AppsPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(115, 32)).unwrap();
    term.draw(|f| p.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

#[test]
fn stops_running_unit_hands_cli_app_to_terminal_and_launches_gui_app_as_transient_unit() {
    let mut p = panel();
    assert!(screen(&mut p).contains("app-sysdeck-firefox-1.service"));

    // Row 0 is the running transient unit -> `t` + `y` stops it.
    press(&mut p, 't');
    press(&mut p, 'y');

    // Row 1 is custom favorite `Btop` (`terminal: true`) -> hands command to Terminal without fork.
    press(&mut p, 'j');
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');
    assert_eq!(p.take_command().as_deref(), Some("btop --utf-force"));

    // Row 2 is `.desktop` `Firefox` (`terminal: false`) -> `f` pins it and `Enter` launches via StartTransientUnit!
    press(&mut p, 'j');
    press(&mut p, 'f');
    key(&mut p, KeyCode::Enter);

    assert_eq!(
        sent(&mut p),
        [
            Request::Act(Action::StopUnit("app-sysdeck-firefox-1.service".into())),
            Request::Act(Action::TogglePin {
                desktop_id: "org.mozilla.firefox.desktop".into(),
                name: "Firefox".into(),
            }),
            Request::Act(Action::LaunchTransient {
                name: "Firefox".into(),
                program: "firefox".into(),
                args: vec!["--new-window".into()],
                gpu: None,
            }),
        ]
    );
}

#[test]
fn creates_custom_favorite_via_option_form_and_filters_catalog() {
    let mut p = panel();
    press(&mut p, 'n');
    type_in(&mut p, "Ghostty");
    key(&mut p, KeyCode::Tab);
    type_in(&mut p, "ghostty --title \"Main Shell\"");
    key(&mut p, KeyCode::Enter);
    press(&mut p, 'y');

    assert_eq!(
        sent(&mut p),
        [Request::Act(Action::SaveFavorite {
            replacing: None,
            app: FavoriteApp {
                name: "Ghostty".into(),
                program: "ghostty".into(),
                args: vec!["--title".into(), "Main Shell".into()],
                terminal: false,
            },
        })]
    );

    press(&mut p, '/');
    type_in(&mut p, "firefox");
    key(&mut p, KeyCode::Enter);
    assert!(screen(&mut p).contains("[filter: firefox]"));

    assert_eq!(p.nixos_note(), None);
    p.declarative = true;
    assert!(p.nixos_note().unwrap().contains("config.toml"));
}

#[test]
fn it_says_once_that_an_application_was_started() {
    let mut p = panel();
    assert!(!p.take_launched());

    p.apply(Box::new(Message::Done(Ok(Outcome::Launched(
        "app.service".to_owned(),
    )))));

    assert!(p.take_launched());
    assert!(!p.take_launched());
}
