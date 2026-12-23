use super::*;

fn all() -> Vec<CalcError> {
    vec![
        CalcError::Empty,
        CalcError::TooLong,
        CalcError::TooManyTokens,
        CalcError::TooDeep,
        CalcError::UnexpectedChar { at: 4 },
        CalcError::BadNumber { at: 4 },
        CalcError::UnexpectedToken { at: 4 },
        CalcError::UnexpectedEnd,
        CalcError::UnknownName { name: "foo".into() },
        CalcError::DivisionByZero,
        CalcError::Domain,
        CalcError::Overflow,
        CalcError::FactorialArgument,
    ]
}

#[test]
fn every_mistake_has_a_sentence_of_its_own() {
    let sentences: Vec<_> = all().iter().map(error_text).collect();
    for sentence in &sentences {
        assert!(!sentence.is_empty());
        assert!(!sentence.contains("err_"), "a key with no text: {sentence}");
        assert!(
            !sentence.contains("%{"),
            "an argument not filled: {sentence}"
        );
    }
    let mut unique = sentences.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), sentences.len());
}

#[test]
fn positions_are_counted_from_one_and_the_limits_are_the_real_ones() {
    assert!(error_text(&CalcError::UnexpectedChar { at: 4 }).contains('5'));
    assert!(error_text(&CalcError::BadNumber { at: 0 }).contains('1'));
    assert!(error_text(&CalcError::UnexpectedToken { at: 9 }).contains("10"));
    assert!(error_text(&CalcError::TooLong).contains("256"));
    assert!(error_text(&CalcError::TooManyTokens).contains("128"));
    assert!(error_text(&CalcError::TooDeep).contains("32"));
    assert!(error_text(&CalcError::FactorialArgument).contains("170"));
    assert!(error_text(&CalcError::UnknownName { name: "foo".into() }).contains("foo"));
}
