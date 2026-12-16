use super::*;

fn member(states: &[&str]) -> Member {
    Member {
        block: None,
        device: "/dev/sdb1".into(),
        slot: 0,
        states: states.iter().map(|s| (*s).to_owned()).collect(),
        read_errors: 0,
    }
}

#[test]
fn a_member_is_a_spare_or_faulty_by_its_states() {
    assert!(member(&["spare"]).is_spare());
    assert!(!member(&["in_sync"]).is_spare());
    assert!(member(&["in_sync", "faulty"]).is_faulty());
    assert!(!member(&[]).is_faulty());
}
