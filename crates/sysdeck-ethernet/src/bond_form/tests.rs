use super::*;

fn member(name: &str) -> Member {
    Member {
        name: name.into(),
        path: format!("/nm/{name}"),
    }
}

fn form() -> BondForm {
    BondForm::new(
        vec![member("eth0"), member("eth1"), member("eth2")],
        vec!["eth0".into(), "eth1".into(), "eth2".into(), "bond0".into()],
    )
}

fn key(form: &mut BondForm, code: KeyCode) -> Outcome {
    form.handle_key(code)
}

fn go_to(form: &mut BondForm, row: Row) {
    let rows = form.rows();
    let place = |row: Row| rows.iter().position(|r| *r == row).unwrap();
    while form.focus != row {
        let way = if place(row) > place(form.focus) {
            KeyCode::Tab
        } else {
            KeyCode::BackTab
        };
        form.handle_key(way);
    }
}

fn choose(form: &mut BondForm, at: usize) {
    go_to(form, Row::Member(at));
    key(form, KeyCode::Char(' '));
}

#[test]
fn the_form_starts_with_the_first_free_name_and_the_default_mode_and_nothing_chosen() {
    let form = form();
    assert_eq!(form.name, "bond1", "bond0 is taken");
    assert_eq!(form.mode(), "active-backup");
    assert!(form.members.iter().all(|(_, on)| !on));
    assert_eq!(form.focus, Row::Name);
    assert_eq!(form.rows().len(), 5);
}

#[test]
fn the_focus_moves_through_every_row_and_stops_at_the_ends() {
    let mut form = form();
    key(&mut form, KeyCode::Up);
    assert_eq!(form.focus, Row::Name);
    key(&mut form, KeyCode::Tab);
    assert_eq!(form.focus, Row::Mode);
    key(&mut form, KeyCode::Down);
    assert_eq!(form.focus, Row::Member(0));
    key(&mut form, KeyCode::BackTab);
    assert_eq!(form.focus, Row::Mode);
    for _ in 0..10 {
        key(&mut form, KeyCode::Tab);
    }
    assert_eq!(form.focus, Row::Member(2));
}

#[test]
fn the_name_takes_printable_text_up_to_the_longest_name() {
    let mut form = form();
    for _ in 0..30 {
        key(&mut form, KeyCode::Backspace);
    }
    assert_eq!(form.name, "");
    for c in "uplink".chars() {
        key(&mut form, KeyCode::Char(c));
    }
    assert_eq!(form.name, "uplink");
    for code in [
        KeyCode::Char(' '),
        KeyCode::Char('\u{f1}'),
        KeyCode::Char('\n'),
    ] {
        key(&mut form, code);
    }
    assert_eq!(form.name, "uplink", "no spaces and no other characters");
    for _ in 0..30 {
        key(&mut form, KeyCode::Char('x'));
    }
    assert_eq!(form.name.len(), MAX_NAME);
}

#[test]
fn the_mode_cycles_both_ways_around() {
    let mut form = form();
    go_to(&mut form, Row::Mode);
    key(&mut form, KeyCode::Right);
    assert_eq!(form.mode(), "balance-xor");
    key(&mut form, KeyCode::Left);
    key(&mut form, KeyCode::Left);
    assert_eq!(form.mode(), "balance-rr");
    key(&mut form, KeyCode::Left);
    assert_eq!(form.mode(), "balance-alb", "it wraps");
    key(&mut form, KeyCode::Char(' '));
    assert_eq!(form.mode(), "balance-rr");
}

#[test]
fn space_chooses_and_unchooses_an_interface() {
    let mut form = form();
    choose(&mut form, 1);
    assert_eq!(
        form.members.iter().map(|(_, on)| *on).collect::<Vec<_>>(),
        [false, true, false]
    );
    choose(&mut form, 1);
    assert!(form.members.iter().all(|(_, on)| !on));
}

#[test]
fn a_good_bond_asks_for_a_yes_and_y_makes_it_with_the_chosen_interfaces() {
    let mut form = form();
    choose(&mut form, 0);
    choose(&mut form, 2);
    assert_eq!(key(&mut form, KeyCode::Enter), Outcome::Open);
    assert!(form.confirming);
    let outcome = key(&mut form, KeyCode::Char('y'));
    assert_eq!(
        outcome,
        Outcome::Create(Command::CreateBond {
            name: "bond1".into(),
            mode: "active-backup".into(),
            members: vec![member("eth0"), member("eth2")],
        })
    );
    assert!(!form.confirming);
}

#[test]
fn any_other_key_than_y_goes_back_to_the_form() {
    let mut form = form();
    choose(&mut form, 0);
    key(&mut form, KeyCode::Enter);
    assert_eq!(key(&mut form, KeyCode::Char('n')), Outcome::Open);
    assert!(!form.confirming);
    assert!(form.members[0].1, "the choice is still there");
}

#[test]
fn a_bond_that_is_not_acceptable_says_why_and_the_next_edit_clears_it() {
    let mut form = form();
    key(&mut form, KeyCode::Enter);
    assert_eq!(form.refusal, Some(Refusal::NoMembers));
    choose(&mut form, 0);
    assert_eq!(form.refusal, None);
    go_to(&mut form, Row::Name);
    for _ in 0..10 {
        key(&mut form, KeyCode::Backspace);
    }
    for c in "bond0".chars() {
        key(&mut form, KeyCode::Char(c));
    }
    key(&mut form, KeyCode::Enter);
    assert_eq!(form.refusal, Some(Refusal::NameTaken));
    assert!(!form.confirming);
}

#[test]
fn an_empty_name_is_refused() {
    let mut form = form();
    choose(&mut form, 0);
    go_to(&mut form, Row::Name);
    for _ in 0..10 {
        key(&mut form, KeyCode::Backspace);
    }
    key(&mut form, KeyCode::Enter);
    assert_eq!(form.refusal, Some(Refusal::BadName));
}

#[test]
fn escape_closes_the_form() {
    assert_eq!(key(&mut form(), KeyCode::Esc), Outcome::Cancelled);
}

#[test]
fn with_every_name_in_use_the_form_still_opens_with_no_name() {
    let taken = (0..100).map(|n| format!("bond{n}")).collect();
    let form = BondForm::new(vec![member("eth0")], taken);
    assert_eq!(form.name, "");
}
