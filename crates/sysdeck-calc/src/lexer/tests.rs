use super::*;

fn tokens(input: &str) -> Vec<Token> {
    tokenize(input)
        .unwrap()
        .into_iter()
        .map(|s| s.token)
        .collect()
}

fn number_of(input: &str) -> f64 {
    match tokens(input).as_slice() {
        [Token::Number(value)] => *value,
        other => panic!("not one number: {other:?}"),
    }
}

#[test]
fn symbols_and_words() {
    assert_eq!(
        tokens("(1+2)*3-4/5^6!"),
        vec![
            Token::Open,
            Token::Number(1.0),
            Token::Plus,
            Token::Number(2.0),
            Token::Close,
            Token::Star,
            Token::Number(3.0),
            Token::Minus,
            Token::Number(4.0),
            Token::Slash,
            Token::Number(5.0),
            Token::Caret,
            Token::Number(6.0),
            Token::Bang,
        ]
    );
    assert_eq!(tokens("x"), vec![Token::Word("x".into())]);
    assert_eq!(
        tokens("SIN Mod π"),
        vec![
            Token::Word("sin".into()),
            Token::Word("mod".into()),
            Token::Word("π".into()),
        ]
    );
}

#[test]
fn typographic_operators_are_accepted() {
    assert_eq!(tokens("2×3÷4−1"), tokens("2*3/4-1"));
}

#[test]
fn numbers_in_all_their_forms() {
    assert_eq!(number_of("12"), 12.0);
    assert_eq!(number_of("1.5"), 1.5);
    assert_eq!(number_of("1,5"), 1.5);
    assert_eq!(number_of(".5"), 0.5);
    assert_eq!(number_of(",5"), 0.5);
    assert_eq!(number_of("5."), 5.0);
    assert_eq!(number_of("5.e1"), 50.0);
    assert_eq!(number_of("1e3"), 1000.0);
    assert_eq!(number_of("1E3"), 1000.0);
    assert_eq!(number_of("2.5e-3"), 0.0025);
    assert_eq!(number_of("2e+2"), 200.0);
}

#[test]
fn an_e_without_digits_is_the_constant() {
    assert_eq!(
        tokens("2e"),
        vec![Token::Number(2.0), Token::Word("e".into())]
    );
    assert_eq!(
        tokens("2e+"),
        vec![Token::Number(2.0), Token::Word("e".into()), Token::Plus]
    );
    assert_eq!(
        tokens("2e-x"),
        vec![
            Token::Number(2.0),
            Token::Word("e".into()),
            Token::Minus,
            Token::Word("x".into())
        ]
    );
}

#[test]
fn two_marks_make_two_numbers() {
    assert_eq!(
        tokens("1.2.3"),
        vec![Token::Number(1.2), Token::Number(0.3)]
    );
}

#[test]
fn a_lone_mark_is_not_a_number() {
    assert_eq!(tokenize("."), Err(CalcError::UnexpectedChar { at: 0 }));
    assert_eq!(tokenize("1 + ,"), Err(CalcError::UnexpectedChar { at: 4 }));
}

#[test]
fn positions_are_in_characters() {
    let spans = tokenize("12 + π").unwrap();
    let at: Vec<usize> = spans.iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0, 3, 5]);
    assert_eq!(tokenize("π # 1"), Err(CalcError::UnexpectedChar { at: 2 }));
}

#[test]
fn numbers_that_do_not_fit_are_refused() {
    assert_eq!(tokenize("1e999"), Err(CalcError::BadNumber { at: 0 }));
    assert_eq!(tokenize("1 + 1e400"), Err(CalcError::BadNumber { at: 4 }));
    assert!(tokenize("1e308").is_ok());
}

#[test]
fn blanks_only_gives_no_tokens() {
    assert_eq!(tokenize("  \t "), Ok(vec![]));
    assert_eq!(tokenize(""), Ok(vec![]));
}

#[test]
fn the_length_limit_counts_characters_not_bytes() {
    let at_the_limit = "π".repeat(MAX_INPUT_CHARS);
    assert!(tokenize(&at_the_limit).is_ok());
    assert_eq!(
        tokenize(&"π".repeat(MAX_INPUT_CHARS + 1)),
        Err(CalcError::TooLong)
    );
    let spaces = " ".repeat(MAX_INPUT_CHARS);
    assert_eq!(tokenize(&spaces), Ok(vec![]));
    assert_eq!(tokenize(&format!("{spaces} ")), Err(CalcError::TooLong));
}

#[test]
fn the_token_limit_is_exact() {
    let at_the_limit = "1+".repeat(MAX_TOKENS / 2);
    assert_eq!(tokenize(&at_the_limit).unwrap().len(), MAX_TOKENS);
    let over = format!("{at_the_limit}1");
    assert_eq!(tokenize(&over), Err(CalcError::TooManyTokens));
}

#[test]
fn blanks_do_not_count_as_tokens() {
    let spaced = "1 + ".repeat(MAX_TOKENS / 2);
    assert_eq!(
        tokenize(&spaced[..MAX_INPUT_CHARS.min(spaced.len())]).map(|t| t.len()),
        Ok(MAX_TOKENS)
    );
}
