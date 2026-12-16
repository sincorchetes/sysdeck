use super::*;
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
fn a_device_is_described_by_its_size_and_what_will_be_erased() {
    assert_eq!(describe("/dev/sdb", 1 << 30, ""), "/dev/sdb (1.0 GiB)");
    assert_eq!(
        describe("/dev/sdb", 1 << 30, "ext4"),
        "/dev/sdb (1.0 GiB, ext4: erased)"
    );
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
fn a_yes_stops_and_anything_else_does_not() {
    let mut stop = Confirm::Stop {
        array: "a".into(),
        name: "data".into(),
    };
    assert!(matches!(
        stop.handle_key(KeyCode::Char('y')),
        Answer::Send(Action::Stop { .. })
    ));
    for key in [
        KeyCode::Char('n'),
        KeyCode::Enter,
        KeyCode::Esc,
        KeyCode::Char('Y'),
    ] {
        let mut stop = Confirm::Stop {
            array: "a".into(),
            name: "data".into(),
        };
        assert!(matches!(stop.handle_key(key), Answer::Cancelled), "{key:?}");
    }
}

#[test]
fn a_typed_question_takes_the_name_with_blanks_around_and_nothing_else() {
    let ask = || Confirm::typed("data".into(), Action::Start { array: "a".into() }, "q");
    let mut right = ask();
    for c in " data ".chars() {
        right.handle_key(KeyCode::Char(c));
    }
    assert!(matches!(right.handle_key(KeyCode::Enter), Answer::Send(_)));
    let mut wrong = ask();
    for c in "Data".chars() {
        wrong.handle_key(KeyCode::Char(c));
    }
    assert!(matches!(wrong.handle_key(KeyCode::Enter), Answer::Wrong));
    let mut empty = ask();
    assert!(
        matches!(empty.handle_key(KeyCode::Enter), Answer::Open),
        "an empty line is not sent"
    );
    assert!(matches!(ask().handle_key(KeyCode::Esc), Answer::Cancelled));
    assert!(matches!(ask().handle_key(KeyCode::Char('d')), Answer::Open));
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
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    let typed = Confirm::typed("x".into(), Action::Start { array: "a".into() }, "Type x");
    terminal.draw(|f| typed.draw(f, f.area())).unwrap();
    let stop = Confirm::Stop {
        array: "a".into(),
        name: "n".into(),
    };
    terminal.draw(|f| stop.draw(f, f.area())).unwrap();
}

#[test]
fn the_question_that_asks_for_a_name_is_drawn_with_what_it_says() {
    use ratatui::{Terminal, backend::TestBackend};
    let typed = Confirm::typed(
        "x".into(),
        Action::Start { array: "a".into() },
        "Type x to go on",
    );
    let mut terminal = Terminal::new(TestBackend::new(100, 12)).unwrap();
    terminal.draw(|f| typed.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = (0..12)
        .flat_map(|y| (0..100).map(move |x| (x, y)))
        .map(|(x, y)| buffer[(x, y)].symbol().to_string())
        .collect();
    assert!(text.contains("Type x to go on") && text.contains("Confirm"));
}
