use super::*;

#[test]
fn a_name_is_one_step_of_printable_characters() {
    assert_eq!(check_name("notes.txt"), Ok(()));
    assert_eq!(check_name(".hidden"), Ok(()));
    assert_eq!(check_name("with space ñ"), Ok(()));
    assert_eq!(check_name(""), Err(NameProblem::Empty));
    assert_eq!(check_name("."), Err(NameProblem::Reserved));
    assert_eq!(check_name(".."), Err(NameProblem::Reserved));
    assert_eq!(check_name("a/b"), Err(NameProblem::NotOneStep));
    assert_eq!(check_name("a\u{1b}b"), Err(NameProblem::ControlCharacter));
    assert_eq!(check_name("a\0b"), Err(NameProblem::ControlCharacter));
}

#[test]
fn the_longest_name_is_255_bytes() {
    assert_eq!(check_name(&"a".repeat(255)), Ok(()));
    assert_eq!(check_name(&"a".repeat(256)), Err(NameProblem::TooLong));
    assert_eq!(check_name(&"ñ".repeat(128)), Err(NameProblem::TooLong));
}

#[test]
fn taken_names_become_numbered_ones_keeping_the_extension() {
    let tried: Vec<String> = candidates("a.txt").take(3).collect();
    assert_eq!(tried, ["a.txt", "a (2).txt", "a (3).txt"]);
    let tried: Vec<String> = candidates("dir").take(2).collect();
    assert_eq!(tried, ["dir", "dir (2)"]);
    let tried: Vec<String> = candidates(".bashrc").take(2).collect();
    assert_eq!(tried, [".bashrc", ".bashrc (2)"]);
}

#[test]
fn there_are_a_hundred_names_at_most() {
    assert_eq!(candidates("a").count(), ATTEMPTS);
    assert_eq!(candidates(&"a".repeat(255)).count(), 1);
}
