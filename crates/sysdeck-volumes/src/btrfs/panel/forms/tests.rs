use super::*;
use crate::btrfs::storage::tests::{guard, pin};
use crate::confirm::Answer;

fn offered(count: usize) -> Vec<(Pinned, String)> {
    (0..count)
        .map(|n| {
            let name = format!("sd{}", (b'a' + u8::try_from(n % 26).unwrap()) as char);
            (pin(&name), format!("/dev/{name}"))
        })
        .collect()
}

fn type_in(form: &mut Form, text: &str) {
    text.chars().for_each(|c| {
        form.handle_key(KeyCode::Char(c));
    });
}

fn refusal(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Open)
}

#[test]
fn only_so_many_devices_are_offered() {
    let Form::NewFilesystem { candidates, .. } = Form::new_filesystem(offered(MAX_OFFERED + 4))
    else {
        panic!("a new filesystem");
    };
    assert_eq!(candidates.len(), MAX_OFFERED);
}

#[test]
fn a_place_has_only_the_characters_a_place_has() {
    let mut form = Form::new_subvolume("fs", guard());
    type_in(&mut form, "a b:c/d.e@f");
    let Form::NewSubvolume { form, .. } = &form else {
        panic!("a subvolume");
    };
    assert_eq!(form.typed(0), "abc/d.e@f");
}

#[test]
fn a_subvolume_is_made_at_a_good_place_and_a_bad_one_is_refused() {
    let mut form = Form::new_subvolume("fs", guard());
    type_in(&mut form, "../x");
    assert!(refusal(&form.handle_key(KeyCode::Enter)));
    for _ in 0..4 {
        form.handle_key(KeyCode::Backspace);
    }
    type_in(&mut form, "home");
    match form.handle_key(KeyCode::Enter) {
        Outcome::Send(Action::CreateSubvolume { fs, name, .. }) => {
            assert_eq!((fs.as_str(), name.as_str()), ("fs", "home"))
        }
        _ => panic!("it was to be sent"),
    }
}

#[test]
fn a_snapshot_is_read_only_until_the_toggle_is_turned() {
    let source = SubvolumePin {
        id: 256,
        path: "home".into(),
    };
    let mut form = Form::snapshot("fs", guard(), source.clone());
    type_in(&mut form, "snap");
    let Outcome::Send(Action::Snapshot {
        source: from,
        dest,
        read_only,
        ..
    }) = form.handle_key(KeyCode::Enter)
    else {
        panic!("it was to be sent");
    };
    assert_eq!((from, dest.as_str(), read_only), (source, "snap", true));
}

#[test]
fn a_snapshot_with_a_bad_place_is_refused() {
    let mut form = Form::snapshot(
        "fs",
        guard(),
        SubvolumePin {
            id: 1,
            path: "a".into(),
        },
    );
    assert!(refusal(&form.handle_key(KeyCode::Enter)));
}

#[test]
fn a_label_is_kept_or_refused() {
    let mut form = Form::label("fs", guard(), "old");
    for _ in 0..3 {
        form.handle_key(KeyCode::Backspace);
    }
    assert!(refusal(&form.handle_key(KeyCode::Enter)));
    type_in(&mut form, "new disk");
    match form.handle_key(KeyCode::Enter) {
        Outcome::Send(Action::SetLabel { label, .. }) => assert_eq!(label, "new disk"),
        _ => panic!("it was to be sent"),
    }
}

#[test]
fn the_device_chosen_is_the_one_added_or_taken_out() {
    let mut add = Form::add_device("fs", guard(), offered(2));
    add.handle_key(KeyCode::Right);
    match add.handle_key(KeyCode::Enter) {
        Outcome::Send(Action::AddDevice { member, .. }) => assert_eq!(member, pin("sdb")),
        _ => panic!("it was to be sent"),
    }
    let members = vec![
        ("/b/one".to_owned(), "one".to_owned()),
        ("/b/two".to_owned(), "two".to_owned()),
    ];
    let mut remove = Form::remove_device("fs", guard(), members);
    match remove.handle_key(KeyCode::Enter) {
        Outcome::Send(Action::RemoveDevice { block, .. }) => assert_eq!(block, "/b/one"),
        _ => panic!("it was to be sent"),
    }
}

#[test]
fn a_form_with_nothing_to_choose_closes() {
    let mut add = Form::add_device("fs", guard(), vec![]);
    assert!(matches!(add.handle_key(KeyCode::Enter), Outcome::Cancelled));
    let mut remove = Form::remove_device("fs", guard(), vec![]);
    assert!(matches!(
        remove.handle_key(KeyCode::Enter),
        Outcome::Cancelled
    ));
    assert!(matches!(
        remove.handle_key(KeyCode::Esc),
        Outcome::Cancelled
    ));
}

fn toggle(form: &mut Form, rows_down: usize) {
    for _ in 0..rows_down {
        form.handle_key(KeyCode::Tab);
    }
    form.handle_key(KeyCode::Char(' '));
}

#[test]
fn a_new_filesystem_needs_a_label_and_enough_devices_for_its_levels() {
    let mut form = Form::new_filesystem(offered(2));
    assert!(refusal(&form.handle_key(KeyCode::Enter)));
    type_in(&mut form, "data");
    assert!(
        refusal(&form.handle_key(KeyCode::Enter)),
        "no device chosen"
    );
    toggle(&mut form, 0); // the refusal left the cursor on the first device
    let Outcome::Confirm(mut confirm) = form.handle_key(KeyCode::Enter) else {
        panic!("it was to be confirmed");
    };
    type_in_confirm(&mut confirm, "data");
    let Answer::Send(Action::CreateFilesystem { label, members, .. }) =
        confirm.handle_key(KeyCode::Enter)
    else {
        panic!("it was to be sent");
    };
    assert_eq!((label.as_str(), members.len()), ("data", 1));
}

fn type_in_confirm(confirm: &mut Confirm<Action>, text: &str) {
    text.chars().for_each(|c| {
        confirm.handle_key(KeyCode::Char(c));
    });
}

fn sent_by_new(form: &mut Form) -> Action {
    let Outcome::Confirm(mut confirm) = form.handle_key(KeyCode::Enter) else {
        panic!("it was to be confirmed");
    };
    type_in_confirm(&mut confirm, "x");
    let Answer::Send(action) = confirm.handle_key(KeyCode::Enter) else {
        panic!("it was to be sent");
    };
    action
}

#[test]
fn a_label_has_no_control_characters_typed_in() {
    let mut form = Form::new_filesystem(offered(1));
    type_in(&mut form, "a\u{7}b");
    let Form::NewFilesystem { form, .. } = &form else {
        panic!("a new filesystem");
    };
    assert_eq!(form.typed(0), "ab");
}

#[test]
fn the_levels_chosen_and_the_devices_ticked_are_the_ones_sent() {
    let mut form = Form::new_filesystem(offered(2));
    type_in(&mut form, "x");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Right); // data: raid1
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Right); // metadata: single
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab); // the second device only
    form.handle_key(KeyCode::Char(' '));
    assert!(refusal(&form.handle_key(KeyCode::Enter)), "raid1 needs two");
    form.handle_key(KeyCode::Char(' '));
    let Action::CreateFilesystem {
        data,
        metadata,
        members,
        ..
    } = sent_by_new(&mut form)
    else {
        panic!("a new filesystem");
    };
    assert_eq!((data.as_str(), metadata.as_str()), ("raid1", "single"));
    assert_eq!(members, [pin("sda"), pin("sdb")]);
}

#[test]
fn only_the_ticked_device_is_sent() {
    let mut form = Form::new_filesystem(offered(2));
    type_in(&mut form, "x");
    for _ in 0..4 {
        form.handle_key(KeyCode::Tab);
    }
    form.handle_key(KeyCode::Char(' '));
    let Action::CreateFilesystem { members, .. } = sent_by_new(&mut form) else {
        panic!("a new filesystem");
    };
    assert_eq!(members, [pin("sdb")]);
}

#[test]
fn a_form_is_drawn_with_its_title() {
    use ratatui::{Terminal, backend::TestBackend};
    let form = Form::label("fs", guard(), "old");
    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("Label of the filesystem"));
}
