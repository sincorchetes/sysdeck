use super::*;

#[test]
fn a_hello_says_its_role_and_nothing_that_is_not_one_is_a_hello() {
    for role in [Role::Owner, Role::Prompter] {
        assert_eq!(role_of(&hello(role)), Some(role));
    }
    let mut other = hello(Role::Owner);
    other[0] = b'X';
    assert_eq!(role_of(&other), None);
    other = hello(Role::Owner);
    other[MAGIC.len()] = 3;
    assert_eq!(role_of(&other), None);
    other[MAGIC.len()] = 0;
    assert_eq!(role_of(&other), None);
    other = hello(Role::Prompter);
    other[HELLO_LEN - 1] = 1;
    assert_eq!(role_of(&other), None);
}

#[test]
fn turns_are_as_many_as_the_most_and_come_back_when_dropped() {
    let turns = Turns::new(2);
    let first = turns.take().unwrap();
    let second = turns.take().unwrap();
    assert!(turns.take().is_none());
    drop(first);
    let third = turns.take();
    assert!(third.is_some());
    assert!(turns.take().is_none());
    drop((second, third));
    assert!(turns.take().is_some());
    assert!(Turns::new(0).take().is_none());
}

#[test]
fn a_call_is_said_by_its_sender_or_as_at_the_door() {
    use zbus::message::Message;
    let on_the_bus = Message::method_call("/a", "List")
        .sender(":1.42")
        .build(&())
        .unwrap();
    assert_eq!(caller(&on_the_bus.header()), ":1.42");
    let at_the_door = Message::method_call("/a", "List").build(&()).unwrap();
    assert_eq!(caller(&at_the_door.header()), AT_THE_DOOR);
}
