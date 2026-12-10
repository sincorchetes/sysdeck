use super::*;

fn add(waiting: &mut Waiting<u8, u64>, client: u8) -> u64 {
    let number = waiting.number();
    waiting.add(number, client, number);
    number
}

#[test]
fn a_program_has_a_bound_of_its_own() {
    let mut waiting = Waiting::default();
    for _ in 0..PER_CLIENT {
        assert!(waiting.has_room(&1));
        add(&mut waiting, 1);
    }
    assert!(!waiting.has_room(&1));
    assert!(waiting.has_room(&2));
}

#[test]
fn all_programs_together_have_a_bound() {
    let mut waiting = Waiting::default();
    for client in 0..IN_ALL / PER_CLIENT {
        for _ in 0..PER_CLIENT {
            add(&mut waiting, client as u8);
        }
    }
    assert!(!waiting.has_room(&200));
}

#[test]
fn a_finished_wait_makes_room() {
    let mut waiting = Waiting::default();
    let first = add(&mut waiting, 1);
    for _ in 1..PER_CLIENT {
        add(&mut waiting, 1);
    }
    waiting.finished(first);
    assert!(waiting.has_room(&1));
}

#[test]
fn the_waits_of_a_program_that_left_are_returned_once() {
    let mut waiting = Waiting::default();
    let first = add(&mut waiting, 1);
    add(&mut waiting, 2);
    let third = add(&mut waiting, 1);
    assert_eq!(waiting.abandoned(|client| *client == 1), [first, third]);
    assert!(waiting.abandoned(|client| *client == 1).is_empty());
    assert_eq!(waiting.abandoned(|_| true).len(), 1);
}
