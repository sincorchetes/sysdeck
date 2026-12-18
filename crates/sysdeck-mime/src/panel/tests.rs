use super::*;
use crate::{
    fixtures::{TestDir, loaded, press, shown},
    work::Reply,
};

fn reply(outcome: Option<Outcome>) -> Reply {
    Reply {
        outcome,
        now: Ok(loaded()),
    }
}

#[test]
fn the_panel_says_what_it_is() {
    let panel = shown();
    assert_eq!(panel.id(), "mime");
    assert_eq!(panel.icon(), "\u{f15b}");
    assert_eq!(panel.title(), "MIME types");
    assert!(panel.help().contains("Enter"));
}

#[test]
fn every_key_is_listed_in_the_help_modal() {
    let groups = shown().shortcuts();
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.as_str()))
        .collect();
    for key in [
        "j/k",
        "PgUp/PgDn",
        "Home/End",
        "/",
        "Enter",
        "x",
        "a",
        "d",
        "r",
        "Esc",
    ] {
        assert!(keys.contains(&key), "{key} is not listed");
    }
    assert_eq!(groups.len(), 3);
    assert!(
        groups
            .iter()
            .all(|g| !g.title.is_empty() && !g.title.contains("keys_"))
    );
}

#[test]
fn opening_reads_the_files_only_if_there_are_folders() {
    assert_eq!(MimePanel::new(None).on_open().len(), 0);
    let dir = TestDir::new();
    assert_eq!(MimePanel::new(Some(dir.layout())).on_open().len(), 1);
}

#[test]
fn a_message_that_is_not_for_the_panel_is_ignored() {
    let mut panel = shown();
    panel.apply(Box::new(7_u32));
    assert!(panel.loaded().is_some() && panel.notice.is_none());
}

#[test]
fn a_reply_replaces_the_data_and_each_outcome_is_told() {
    let cases = [
        (
            Outcome::Done(Op::SetDefault),
            "The default application was set",
            true,
        ),
        (
            Outcome::Done(Op::UnsetDefault),
            "The default application was unset",
            true,
        ),
        (Outcome::Done(Op::Add), "The application was added", true),
        (
            Outcome::Done(Op::Remove),
            "The application was removed",
            true,
        ),
        (Outcome::Changed, "changed by someone else", false),
        (
            Outcome::Failed("disk\u{1b} full".into()),
            "That could not be done: disk  full",
            false,
        ),
    ];
    rust_i18n::set_locale("en-US");
    for (outcome, text, good) in cases {
        let mut panel = MimePanel::new(None);
        panel.apply(Box::new(reply(Some(outcome))));
        let (said, ok) = panel.notice.unwrap();
        assert!(said.contains(text), "{said}");
        assert_eq!(ok, good);
        assert_eq!(panel.visible.len(), 4);
    }
}

#[test]
fn a_reload_tells_nothing_and_keeps_the_cursor_on_the_same_type() {
    let mut panel = shown();
    press(&mut panel, &[KeyCode::Down, KeyCode::Down]);
    panel.notice = Some(("old".into(), true));
    panel.apply(Box::new(reply(None)));
    assert_eq!(panel.current().unwrap().name, "text/html");
    assert_eq!(panel.cursor, 2);
}

#[test]
fn a_reply_that_leaves_fewer_types_keeps_the_cursor_inside() {
    let mut panel = shown();
    panel.cursor = 3;
    let mut fewer = loaded();
    fewer.rows.truncate(2);
    panel.apply(Box::new(Reply {
        outcome: None,
        now: Ok(fewer),
    }));
    assert_eq!(panel.cursor, 1);
    assert_eq!(panel.visible, [0, 1]);
}

#[test]
fn a_file_that_cannot_be_used_empties_the_list() {
    let mut panel = shown();
    panel.apply(Box::new(Reply {
        outcome: None,
        now: Err(crate::load::Unusable {
            path: "/p".into(),
            why: "w".into(),
        }),
    }));
    assert!(panel.visible.is_empty() && panel.current().is_none() && panel.loaded().is_none());
}
