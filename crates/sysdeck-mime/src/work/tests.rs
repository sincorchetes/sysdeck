use super::*;
use crate::fixtures::TestDir;

fn change(dir: &TestDir, op: Op, mime: &str, id: &str) -> Change {
    Change {
        op,
        mime: mime.into(),
        id: id.into(),
        loaded: dir.loaded().config.user().clone(),
    }
}

fn write_one(dir: &TestDir, op: Op, mime: &str, id: &str) -> Reply {
    let request = Request::Write(change(dir, op, mime, id));
    run(&dir.layout(), request)
}

const LIST: &str = "config/mimeapps.list";

#[test]
fn a_reload_writes_nothing_and_says_nothing() {
    let dir = TestDir::new();
    let reply = run(&dir.dirs(), Request::Reload);
    assert_eq!(reply.outcome, None);
    assert_eq!(reply.now.unwrap().rows.len(), 3);
    assert_eq!(dir.read(LIST), "");
}

#[test]
fn setting_a_default_writes_it_and_reads_the_files_again() {
    let dir = TestDir::new();
    dir.dirs();
    let reply = write_one(&dir, Op::SetDefault, "text/html", "editor.desktop");
    assert_eq!(reply.outcome, Some(Outcome::Done(Op::SetDefault)));
    assert_eq!(
        dir.read(LIST),
        "[Default Applications]\ntext/html=editor.desktop;\n"
    );
    let now = reply.now.unwrap();
    let html = now.rows.iter().find(|r| r.name == "text/html").unwrap();
    assert_eq!(
        (html.default.as_deref(), html.explicit),
        (Some("Editor"), true)
    );
}

#[test]
fn unsetting_a_default_takes_it_out_of_the_file() {
    let dir = TestDir::new();
    dir.write(LIST, "[Default Applications]\ntext/html=editor.desktop;\n");
    let reply = write_one(&dir, Op::UnsetDefault, "text/html", "");
    assert_eq!(reply.outcome, Some(Outcome::Done(Op::UnsetDefault)));
    assert!(!dir.read(LIST).contains("text/html"));
}

#[test]
fn adding_and_removing_an_association_go_to_their_groups() {
    let dir = TestDir::new();
    dir.dirs();
    let added = write_one(&dir, Op::Add, "text/plain", "browser.desktop");
    assert_eq!(added.outcome, Some(Outcome::Done(Op::Add)));
    assert!(
        dir.read(LIST)
            .contains("[Added Associations]\ntext/plain=browser.desktop;")
    );
    let removed = write_one(&dir, Op::Remove, "text/html", "browser.desktop");
    assert_eq!(removed.outcome, Some(Outcome::Done(Op::Remove)));
    assert!(
        dir.read(LIST)
            .contains("[Removed Associations]\ntext/html=browser.desktop;")
    );
}

#[test]
fn a_file_changed_by_someone_else_is_not_overwritten() {
    let dir = TestDir::new();
    dir.dirs();
    let seen = change(&dir, Op::SetDefault, "text/html", "editor.desktop");
    let theirs = "[Default Applications]\ntext/html=browser.desktop;\n";
    dir.write(LIST, theirs);
    let reply = run(&dir.layout(), Request::Write(seen));
    assert_eq!(reply.outcome, Some(Outcome::Changed));
    assert_eq!(dir.read(LIST), theirs);
    let now = reply.now.unwrap();
    let html = now.rows.iter().find(|r| r.name == "text/html").unwrap();
    assert_eq!(
        (html.default.as_deref(), html.explicit),
        (Some("Browser"), true)
    );
}

#[test]
fn a_name_that_is_not_valid_is_refused_and_nothing_is_written() {
    let dir = TestDir::new();
    dir.dirs();
    let reply = write_one(&dir, Op::SetDefault, "text/html", "bad;id.desktop");
    assert!(
        matches!(reply.outcome, Some(Outcome::Failed(_))),
        "{reply:?}"
    );
    let reply = write_one(&dir, Op::Add, "not a type", "editor.desktop");
    assert!(
        matches!(reply.outcome, Some(Outcome::Failed(_))),
        "{reply:?}"
    );
    assert_eq!(dir.read(LIST), "");
}

#[test]
fn a_file_that_cannot_be_used_is_never_overwritten() {
    let dir = TestDir::new();
    let loaded = dir.loaded();
    let bad = "[Default Applications]\n\0\n";
    dir.write(LIST, bad);
    let change = Change {
        op: Op::SetDefault,
        mime: "text/html".into(),
        id: "editor.desktop".into(),
        loaded: loaded.config.user().clone(),
    };
    let reply = run(&dir.layout(), Request::Write(change));
    assert!(reply.outcome.is_some() && reply.outcome != Some(Outcome::Done(Op::SetDefault)));
    assert!(reply.now.is_err());
    assert_eq!(dir.read(LIST), bad);
}
