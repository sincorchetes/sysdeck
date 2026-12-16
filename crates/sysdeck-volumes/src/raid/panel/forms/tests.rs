use super::*;
use crate::candidates::Pinned;
use crate::raid::storage::tests::pin;

fn offered(count: usize) -> Vec<(Pinned, String)> {
    (0..count)
        .map(|n| {
            let name = format!("sd{}", (b'a' + u8::try_from(n % 26).unwrap()) as char);
            (pin(&name), format!("/dev/{name}"))
        })
        .collect()
}

fn press(form: &mut Form, keys: &[KeyCode]) {
    for key in keys {
        assert!(matches!(form.handle_key(*key), Outcome::Open), "{key:?}");
    }
}

fn type_in(form: &mut Form, text: &str) {
    for c in text.chars() {
        form.handle_key(KeyCode::Char(c));
    }
}

#[test]
fn only_so_many_devices_are_offered() {
    let Form::New { candidates, .. } = Form::new_array(offered(MAX_OFFERED + 5)) else {
        panic!("a new array");
    };
    assert_eq!(candidates.len(), MAX_OFFERED);
}

#[test]
fn a_mirror_has_no_chunk_and_the_other_levels_have_the_one_chosen() {
    for (level_keys, chunk_keys, expected) in [(0, 3, 0_u32), (1, 3, 256), (1, 0, 0)] {
        let mut form = Form::new_array(offered(3));
        for _ in 0..level_keys {
            press(&mut form, &[KeyCode::Right]);
        }
        press(&mut form, &[KeyCode::Tab]);
        type_in(&mut form, "x");
        press(&mut form, &[KeyCode::Tab]);
        for _ in 0..chunk_keys {
            press(&mut form, &[KeyCode::Right]);
        }
        for _ in 0..3 {
            press(&mut form, &[KeyCode::Tab, KeyCode::Char(' ')]);
        }
        let Outcome::Confirm(Confirm::Typed {
            action: Action::Create {
                chunk_kib, level, ..
            },
            ..
        }) = form.handle_key(KeyCode::Enter)
        else {
            panic!("it is complete");
        };
        assert_eq!(
            (level.as_str(), chunk_kib),
            (if level_keys == 0 { "raid1" } else { "raid5" }, expected)
        );
    }
}

#[test]
fn a_new_array_with_too_few_disks_says_how_many_it_needs() {
    let mut form = Form::new_array(offered(3));
    press(&mut form, &[KeyCode::Right, KeyCode::Tab]);
    type_in(&mut form, "x");
    press(
        &mut form,
        &[
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Char(' '),
            KeyCode::Tab,
            KeyCode::Char(' '),
        ],
    );
    assert!(
        matches!(form.handle_key(KeyCode::Enter), Outcome::Open),
        "raid5 takes three"
    );
}

#[test]
fn a_name_with_signs_is_not_typed() {
    let mut form = Form::new_array(offered(2));
    press(&mut form, &[KeyCode::Tab]);
    type_in(&mut form, "a b:c/d.e-f_g");
    let Form::New { form, .. } = &form else {
        panic!("a new array");
    };
    assert_eq!(form.typed(1), "abcd.e-f_g");
}

#[test]
fn a_form_with_nothing_to_choose_closes() {
    let mut add = Form::add("a", vec![]);
    assert!(matches!(add.handle_key(KeyCode::Enter), Outcome::Cancelled));
    let mut remove = Form::remove("a", vec![]);
    assert!(matches!(
        remove.handle_key(KeyCode::Enter),
        Outcome::Cancelled
    ));
}

#[test]
fn the_forms_are_drawn() {
    use ratatui::{Terminal, backend::TestBackend};
    let forms = [
        Form::sync("a"),
        Form::add("a", offered(2)),
        Form::remove("a", vec![("b".into(), "/dev/sdc".into())]),
        Form::new_array(offered(2)),
    ];
    for (form, wanted) in forms.iter().zip([
        "Check an array",
        "Add a disk",
        "Take a disk out",
        "New array",
    ]) {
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
