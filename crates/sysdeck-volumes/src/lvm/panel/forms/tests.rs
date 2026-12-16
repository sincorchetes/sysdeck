use super::*;
use crate::lvm::storage::tests::pin;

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

#[test]
fn only_so_many_devices_are_offered() {
    let Form::NewGroup { candidates, .. } = Form::new_group(offered(MAX_OFFERED + 5)) else {
        panic!("a new group");
    };
    assert_eq!(candidates.len(), MAX_OFFERED);
}

#[test]
fn a_name_has_only_the_characters_a_name_has() {
    let mut form = Form::new_group(offered(1));
    type_in(&mut form, "a b/c:d.e+f-g_h");
    let Form::NewGroup { form, .. } = &form else {
        panic!("a new group");
    };
    assert_eq!(form.typed(0), "abcd.e+f-g_h");
}

#[test]
fn a_size_is_typed_with_letters_and_digits_only() {
    let mut form = Form::new_volume("g", 100);
    form.handle_key(KeyCode::Tab);
    type_in(&mut form, "1.5 G!");
    let Form::NewVolume { form, .. } = &form else {
        panic!("a new volume");
    };
    assert_eq!(form.typed(1), "15G");
}

#[test]
fn a_form_with_nothing_to_choose_closes() {
    let mut form = Form::add_device("g", vec![]);
    assert!(matches!(
        form.handle_key(KeyCode::Enter),
        Outcome::Cancelled
    ));
    assert!(matches!(form.handle_key(KeyCode::Esc), Outcome::Cancelled));
}

#[test]
fn the_new_size_of_a_volume_is_at_most_what_it_has_and_what_is_free() {
    let guard = VolumeGuard { uuid: "u".into() };
    let mut form = Form::grow("v", guard, None, 30, 70);
    type_in(&mut form, "max");
    let Outcome::Send(Action::GrowVolume { new_size, .. }) = form.handle_key(KeyCode::Enter) else {
        panic!("it is a size");
    };
    assert_eq!(new_size, 100);
}

#[test]
fn what_is_not_a_size_keeps_the_box_open_on_its_row() {
    for text in ["", "G", "5X", "0"] {
        let mut form = Form::grow("v", VolumeGuard { uuid: "u".into() }, None, 30, 70);
        type_in(&mut form, text);
        assert!(
            matches!(form.handle_key(KeyCode::Enter), Outcome::Open),
            "{text:?}"
        );
    }
}

#[test]
fn the_forms_are_drawn() {
    use ratatui::{Terminal, backend::TestBackend};
    let guard = VolumeGuard { uuid: "u".into() };
    let forms = [
        (Form::new_group(offered(2)), "New volume group"),
        (Form::add_device("g", offered(2)), "Add a disk"),
        (Form::new_volume("g", 5 << 30), "New volume (5.0 GiB free)"),
        (
            Form::grow("v", guard, None, 1 << 30, 2 << 30),
            "now 1.0 GiB, 2.0 GiB free",
        ),
        (Form::snapshot("v", 1 << 30), "Snapshot (1.0 GiB free)"),
    ];
    for (form, wanted) in &forms {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| form.draw(f, f.area())).unwrap();
        let buffer = terminal.backend().buffer();
        let text: String = (0..24)
            .flat_map(|y| (0..100).map(move |x| (x, y)))
            .map(|(x, y)| buffer[(x, y)].symbol().to_string())
            .collect();
        assert!(text.contains(wanted), "{wanted}");
    }
}
