use super::*;

#[test]
fn the_words_are_the_runs_that_are_not_blank_in_lower_case() {
    let query = Query::parse("  Report\t2024\nFINAL  ").unwrap();
    assert_eq!(query.words(), ["report", "2024", "final"]);
    assert_eq!(Query::parse("one").unwrap().words(), ["one"]);
}

#[test]
fn nothing_to_look_for_is_an_error_and_not_a_list() {
    for text in ["", " ", "   \t\n ", "\u{a0}\u{2003}"] {
        assert_eq!(Query::parse(text), Err(QueryError::Empty), "{text:?}");
    }
}

#[test]
fn the_length_limit_is_in_bytes_and_exact() {
    let at_the_limit = "a".repeat(MAX_QUERY_BYTES);
    assert!(Query::parse(&at_the_limit).is_ok());
    assert_eq!(
        Query::parse(&format!("{at_the_limit}a")),
        Err(QueryError::TooLong)
    );
    let two_bytes = "é".repeat(MAX_QUERY_BYTES / 2);
    assert!(Query::parse(&two_bytes).is_ok());
    assert_eq!(
        Query::parse(&format!("{two_bytes}é")),
        Err(QueryError::TooLong)
    );
    // Blanks count too: a question is bounded before it is split.
    assert_eq!(
        Query::parse(&" ".repeat(MAX_QUERY_BYTES + 1)),
        Err(QueryError::TooLong)
    );
}

#[test]
fn the_word_limit_is_exact() {
    let words = |n: usize| {
        (0..n)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(
        Query::parse(&words(MAX_WORDS)).unwrap().words().len(),
        MAX_WORDS
    );
    assert_eq!(
        Query::parse(&words(MAX_WORDS + 1)),
        Err(QueryError::TooManyWords)
    );
}

#[test]
fn lower_case_is_the_one_of_unicode() {
    assert_eq!(
        Query::parse("ÑANDÚ Éclair").unwrap().words(),
        ["ñandú", "éclair"]
    );
}

#[test]
fn every_error_says_something_of_its_own() {
    let said = [
        QueryError::Empty,
        QueryError::TooLong,
        QueryError::TooManyWords,
    ]
    .map(|error| error.to_string());
    assert!(said.iter().all(|text| !text.is_empty()));
    assert_ne!(said[0], said[1]);
    assert_ne!(said[1], said[2]);
    assert_ne!(said[0], said[2]);
}
