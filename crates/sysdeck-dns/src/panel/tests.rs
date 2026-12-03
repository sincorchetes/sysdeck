use super::*;
use crate::{
    model::{Query, Source},
    testing::{ip, loaded, press, sent, type_text},
};

#[test]
fn nothing_is_read_until_the_panel_is_opened_and_then_once() {
    let mut panel = DnsPanel::new();
    assert!(matches!(panel.status, Load::Idle));
    assert_eq!(panel.on_open().len(), 1);
    assert!(panel.on_open().is_empty());
    assert!(matches!(panel.status, Load::Loading));
    panel.apply(Box::new(Message::Snapshot(Err("no bus".into()))));
    assert!(matches!(panel.status, Load::Failed(_)));
}

#[test]
fn slash_opens_a_box_that_takes_every_key_and_a_good_name_is_looked_up() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('/'));
    assert!(panel.captures_text());
    type_text(&mut panel, "kernel.org");
    press(&mut panel, KeyCode::Enter);
    assert!(!panel.captures_text());
    assert_eq!(
        sent(&mut panel),
        [Command::Lookup(Query::Name("kernel.org".into()))]
    );
    assert_eq!(panel.pending, 1);
}

#[test]
fn an_address_is_looked_up_as_an_address() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Enter);
    type_text(&mut panel, "1.1.1.1");
    press(&mut panel, KeyCode::Enter);
    assert_eq!(
        sent(&mut panel),
        [Command::Lookup(Query::Address(ip("1.1.1.1")))]
    );
}

#[test]
fn something_that_cannot_be_asked_keeps_the_box_open_and_says_so() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('/'));
    type_text(&mut panel, "a b;rm");
    press(&mut panel, KeyCode::Enter);
    assert!(panel.captures_text());
    assert!(panel.notice.is_some());
    assert!(sent(&mut panel).is_empty());
    press(&mut panel, KeyCode::Esc);
    assert!(!panel.captures_text());
}

#[test]
fn f_flushes_x_resets_and_r_reads_again() {
    let mut panel = loaded();
    for key in ['f', 'x', 'r'] {
        press(&mut panel, KeyCode::Char(key));
    }
    assert_eq!(
        sent(&mut panel),
        [Command::Flush, Command::ResetStatistics, Command::Refresh]
    );
}

#[test]
fn the_answers_and_the_failures_are_kept_and_pending_goes_down() {
    let mut panel = loaded();
    panel.pending = 2;
    let answer = Answer {
        query: Query::Name("a.b".into()),
        results: vec!["1.2.3.4".into()],
        canonical: None,
        from: Source::default(),
    };
    panel.apply(Box::new(Message::Looked(Ok(answer.clone()))));
    assert_eq!(panel.looked, Some(Ok(answer)));
    assert_eq!(panel.pending, 1);
    panel.apply(Box::new(Message::Done(Err("denied".into()))));
    assert_eq!(panel.pending, 0);
    assert!(panel.notice.as_deref().unwrap().contains("denied"));
    panel.apply(Box::new(Message::Looked(Err("not found".into()))));
    assert_eq!(panel.looked, Some(Err("not found".into())));
}

#[test]
fn the_keys_scroll_and_home_goes_back_to_the_top() {
    let mut panel = loaded();
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::PageDown);
    assert!(panel.scroll.offset() > 0);
    press(&mut panel, KeyCode::Home);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn keys_with_the_focus_on_the_sidebar_and_messages_of_others_are_ignored() {
    let mut panel = loaded();
    assert!(
        panel
            .handle_key(KeyCode::Char('f'), Focus::Sidebar)
            .is_empty()
    );
    assert!(sent(&mut panel).is_empty());
    panel.apply(Box::new(7_u8));
    assert!(matches!(panel.status, Load::Ready(_)));
}

#[test]
fn the_help_lists_the_keys() {
    let keys: Vec<_> = loaded()
        .shortcuts()
        .iter()
        .flat_map(|g| g.shortcuts.iter().map(|s| s.keys.to_string()))
        .collect();
    for wanted in ["f", "x", "r"] {
        assert!(keys.iter().any(|k| k == wanted), "{wanted}");
    }
}
