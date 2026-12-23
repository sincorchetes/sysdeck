//! The public entry point: text in, text out, as the panel uses it.

use sysdeck_calc::{
    Angle, CalcError, DecimalMark, Env, MAX_DEPTH, MAX_INPUT_CHARS, MAX_TOKENS, display, evaluate,
};

fn shown(input: &str) -> String {
    let value = evaluate(input, &Env::default()).unwrap();
    display(value, DecimalMark::Dot).unwrap()
}

#[test]
fn a_table_of_expressions() {
    for (input, expected) in [
        ("1+2*3", "7"),
        ("(1+2)*3", "9"),
        ("0.1+0.2", "0.3"),
        ("0,1+0,2", "0.3"),
        ("10/4", "2.5"),
        ("2^0.5", "1.41421356237"),
        ("-2^2", "-4"),
        ("(-2)^2", "4"),
        ("2^-1", "0.5"),
        ("5!/(3!*2!)", "10"),
        ("sin(30)", "0.5"),
        ("cos(60)", "0.5"),
        ("sin(180)", "0"),
        ("sqrt(2)^2", "2"),
        ("ln(e^2)", "2"),
        ("log(1e6)", "6"),
        ("1e3+1", "1001"),
        ("100 mod 7", "2"),
        ("2×3÷4", "1.5"),
        ("1-1", "0"),
        ("0*-1", "0"),
        ("-0", "0"),
        (" 7 ", "7"),
    ] {
        assert_eq!(shown(input), expected, "{input}");
    }
}

#[test]
fn the_angle_mode_changes_the_trigonometry() {
    let sin_of = |angle| {
        evaluate(
            "sin(90)",
            &Env {
                angle,
                ans: 0.0,
                memory: 0.0,
            },
        )
        .unwrap()
    };
    assert_eq!(sin_of(Angle::Degrees), 1.0);
    assert!((sin_of(Angle::Radians) - 0.893_996_663_600_558).abs() < 1e-12);
    assert!((sin_of(Angle::Gradians) - 0.987_688_340_595_138).abs() < 1e-12);
}

#[test]
fn ans_chains_results() {
    let mut env = Env::default();
    env.ans = evaluate("6*7", &env).unwrap();
    assert_eq!(evaluate("ans/2", &env), Ok(21.0));
}

#[test]
fn every_limit_is_an_error_not_a_panic() {
    let env = Env::default();
    assert_eq!(evaluate("", &env), Err(CalcError::Empty));
    assert_eq!(
        evaluate(&"1".repeat(MAX_INPUT_CHARS + 1), &env),
        Err(CalcError::TooLong)
    );
    assert_eq!(
        evaluate(&"1+".repeat(MAX_TOKENS), &env),
        Err(CalcError::TooManyTokens)
    );
    assert_eq!(
        evaluate(&format!("{}1", "-".repeat(MAX_DEPTH + 1)), &env),
        Err(CalcError::TooDeep)
    );
}

#[test]
fn the_longest_allowed_input_is_evaluated() {
    let env = Env::default();
    let digits = "9".repeat(MAX_INPUT_CHARS);
    assert!(evaluate(&digits, &env).unwrap() > 1e255);
    let sum = format!("1{}", "+1".repeat(63));
    assert_eq!(evaluate(&sum, &env), Ok(64.0));
}
