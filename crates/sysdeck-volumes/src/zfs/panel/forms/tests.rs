use super::*;
use crate::zfs::model::tests::block;

fn offered(count: usize) -> Vec<(Pinned, String)> {
    (0..count)
        .map(|n| {
            let name = format!("sd{}", (b'a' + u8::try_from(n % 26).unwrap()) as char);
            let b = block(&name);
            (
                Pinned {
                    block: b.path,
                    device: b.device.clone(),
                    size: b.size,
                },
                b.device,
            )
        })
        .collect()
}

fn type_in(form: &mut Form, text: &str) {
    text.chars().for_each(|c| {
        form.handle_key(KeyCode::Char(c));
    });
}

fn is_open(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Open)
}

fn request(outcome: Outcome) -> Request {
    match outcome {
        Outcome::Send(Action::Run(request)) => request,
        Outcome::Confirm(Confirm::Typed {
            action: Action::Run(request),
            ..
        }) => request,
        _ => panic!("a request was to be made"),
    }
}

#[test]
fn only_so_many_disks_are_offered() {
    let Form::NewPool { candidates, .. } = Form::new_pool(offered(MAX_OFFERED + 4)) else {
        panic!("a new pool");
    };
    assert_eq!(candidates.len(), MAX_OFFERED);
}

#[test]
fn a_name_has_only_the_characters_a_name_has_and_a_path_also_the_slash() {
    let mut pool = Form::new_pool(offered(1));
    type_in(&mut pool, "a b/c:d.e-f_g");
    let Form::NewPool { form, .. } = &pool else {
        panic!("a new pool")
    };
    assert_eq!(form.typed(0), "abc:d.e-f_g");
    let mut dataset = Form::new_dataset("tank");
    type_in(&mut dataset, "a b/c");
    let Form::NewDataset { form, .. } = &dataset else {
        panic!("a dataset")
    };
    assert_eq!(form.typed(0), "ab/c");
    let mut value = Form::property("tank", "1");
    value.handle_key(KeyCode::Tab);
    type_in(&mut value, "a\u{7}/b c");
    let Form::Property { form, .. } = &value else {
        panic!("a property")
    };
    assert_eq!(form.typed(1), "a/b c");
}

#[test]
fn a_pool_needs_a_good_name_and_the_disks_its_layout_needs() {
    let mut form = Form::new_pool(offered(3));
    assert!(is_open(&form.handle_key(KeyCode::Enter)), "no name");
    type_in(&mut form, "tank");
    assert!(is_open(&form.handle_key(KeyCode::Enter)), "no disk");
    form.handle_key(KeyCode::BackTab); // the refusal left the cursor on the first disk
    form.handle_key(KeyCode::Right); // mirror
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Char(' '));
    assert!(
        is_open(&form.handle_key(KeyCode::Enter)),
        "a mirror of one disk"
    );
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Char(' '));
    let made = request(form.handle_key(KeyCode::Enter));
    assert_eq!(
        made.fields(),
        ["create-pool", "tank", "mirror", "/dev/sda", "/dev/sdb"]
    );
}

#[test]
fn a_pool_is_not_named_as_a_word_of_the_command_line() {
    let mut form = Form::new_pool(offered(1));
    type_in(&mut form, "mirror");
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Tab);
    form.handle_key(KeyCode::Char(' '));
    assert!(is_open(&form.handle_key(KeyCode::Enter)));
}

#[test]
fn a_dataset_is_made_inside_its_parent() {
    let mut form = Form::new_dataset("tank/home");
    type_in(&mut form, "-x");
    assert!(is_open(&form.handle_key(KeyCode::Enter)));
    form.handle_key(KeyCode::Backspace);
    form.handle_key(KeyCode::Backspace);
    type_in(&mut form, "me");
    assert_eq!(
        request(form.handle_key(KeyCode::Enter)).fields(),
        ["create-dataset", "tank/home/me"]
    );
}

#[test]
fn a_snapshot_carries_the_guid_it_was_chosen_with() {
    let mut form = Form::snapshot("tank/home", "42");
    assert!(is_open(&form.handle_key(KeyCode::Enter)), "no name");
    type_in(&mut form, "mon");
    assert_eq!(
        request(form.handle_key(KeyCode::Enter)).fields(),
        ["snapshot", "tank/home", "42", "mon"]
    );
}

#[test]
fn a_property_takes_the_value_of_its_kind() {
    let mut form = Form::property("tank", "7");
    form.handle_key(KeyCode::Right); // quota
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "ten");
    assert!(is_open(&form.handle_key(KeyCode::Enter)));
    (0..3).for_each(|_| {
        form.handle_key(KeyCode::Backspace);
    });
    type_in(&mut form, "10G");
    assert_eq!(
        request(form.handle_key(KeyCode::Enter)).fields(),
        ["set", "tank", "7", "quota", "10G"]
    );
}

#[test]
fn a_form_can_be_left_and_is_drawn_with_its_title() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut form = Form::snapshot("tank/home", "1");
    let mut terminal = Terminal::new(TestBackend::new(90, 12)).unwrap();
    terminal.draw(|f| form.draw(f, f.area())).unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("Snapshot of tank/home"));
    assert!(matches!(form.handle_key(KeyCode::Esc), Outcome::Cancelled));
}
