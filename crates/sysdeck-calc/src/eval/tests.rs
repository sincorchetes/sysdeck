use super::*;
use crate::evaluate as run;

fn value(input: &str) -> f64 {
    run(input, &Env::default()).unwrap()
}

fn error(input: &str) -> CalcError {
    run(input, &Env::default()).unwrap_err()
}

#[test]
fn the_four_operations() {
    assert_eq!(value("1+2"), 3.0);
    assert_eq!(value("5-8"), -3.0);
    assert_eq!(value("6*7"), 42.0);
    assert_eq!(value("7/2"), 3.5);
    assert_eq!(value("2+3*4-10/5"), 12.0);
}

#[test]
fn unary_minus_against_the_power() {
    assert_eq!(value("-2^2"), -4.0);
    assert_eq!(value("(-2)^2"), 4.0);
    assert_eq!(value("2^-2"), 0.25);
    assert_eq!(value("-2^-2"), -0.25);
    assert_eq!(value("2^3^2"), 512.0);
    assert_eq!(value("(2^3)^2"), 64.0);
    assert_eq!(value("2^3!"), 64.0);
    assert_eq!(value("--2"), 2.0);
}

#[test]
fn the_remainder_has_the_sign_of_the_divisor() {
    assert_eq!(value("7 mod 3"), 1.0);
    assert_eq!(value("-1 mod 5"), 4.0);
    assert_eq!(value("1 mod -5"), -4.0);
    assert_eq!(value("-7 mod -3"), -1.0);
    assert_eq!(value("6 mod 3"), 0.0);
    assert_eq!(value("-6 mod 3"), 0.0);
    assert_eq!(value("5.5 mod 2"), 1.5);
}

#[test]
fn division_by_zero_in_each_form() {
    assert_eq!(error("1/0"), CalcError::DivisionByZero);
    assert_eq!(error("1/(2-2)"), CalcError::DivisionByZero);
    assert_eq!(error("1/-0"), CalcError::DivisionByZero);
    assert_eq!(error("0/0"), CalcError::DivisionByZero);
    assert_eq!(error("5 mod 0"), CalcError::DivisionByZero);
    assert_eq!(error("0^-1"), CalcError::DivisionByZero);
    assert_eq!(value("0/5"), 0.0);
    assert_eq!(value("0^0"), 1.0);
    assert_eq!(value("0^2"), 0.0);
}

#[test]
fn the_power() {
    assert_eq!(value("2^10"), 1024.0);
    assert_eq!(value("4^0.5"), 2.0);
    assert_eq!(value("(-8)^3"), -512.0);
    assert_eq!(error("(-8)^0.5"), CalcError::Domain);
    assert_eq!(error("10^400"), CalcError::Overflow);
    assert_eq!(error("(-10)^401"), CalcError::Overflow);
}

#[test]
fn results_too_big_are_refused() {
    assert_eq!(error("1e308*10"), CalcError::Overflow);
    assert_eq!(error("1e308+1e308"), CalcError::Overflow);
    assert_eq!(error("-1e308-1e308"), CalcError::Overflow);
    assert_eq!(error("1e308/0.1"), CalcError::Overflow);
    assert_eq!(value("1e308"), 1e308);
}

#[test]
fn factorials() {
    assert_eq!(value("0!"), 1.0);
    assert_eq!(value("1!"), 1.0);
    assert_eq!(value("2!"), 2.0);
    assert_eq!(value("5!"), 120.0);
    assert_eq!(value("10!"), 3_628_800.0);
    assert_eq!(value("(2+3)!"), 120.0);
    assert!(value("170!") > 7.25e306);
    assert_eq!(error("171!"), CalcError::FactorialArgument);
    assert_eq!(error("(-1)!"), CalcError::FactorialArgument);
    assert_eq!(error("2.5!"), CalcError::FactorialArgument);
    assert_eq!(error("1e300!"), CalcError::FactorialArgument);
    assert_eq!(value("(1-1)!"), 1.0);
}

#[test]
fn constants_and_ans() {
    assert_eq!(value("pi"), std::f64::consts::PI);
    assert_eq!(value("π"), std::f64::consts::PI);
    assert_eq!(value("e"), std::f64::consts::E);
    let env = Env {
        ans: 41.0,
        ..Env::default()
    };
    assert_eq!(run("ans+1", &env), Ok(42.0));
    assert_eq!(run("ans", &Env::default()), Ok(0.0));
}

#[test]
fn errors_come_out_of_nested_places() {
    assert_eq!(error("1+(1/0)"), CalcError::DivisionByZero);
    assert_eq!(error("(1/0)+1"), CalcError::DivisionByZero);
    assert_eq!(error("sqrt(1/0)"), CalcError::DivisionByZero);
    assert_eq!(error("-(1/0)"), CalcError::DivisionByZero);
    assert_eq!(error("(1/0)!"), CalcError::DivisionByZero);
}

#[test]
fn finite_names_what_is_wrong() {
    assert_eq!(finite(1.0), Ok(1.0));
    assert_eq!(finite(f64::NAN), Err(CalcError::Domain));
    assert_eq!(finite(f64::INFINITY), Err(CalcError::Overflow));
    assert_eq!(finite(f64::NEG_INFINITY), Err(CalcError::Overflow));
}

#[test]
fn the_memory_is_what_the_environment_keeps() {
    let env = Env {
        memory: 5.5,
        ..Env::default()
    };
    assert_eq!(run("mem*2", &env), Ok(11.0));
    assert_eq!(run("mem", &Env::default()), Ok(0.0));
    let both = Env {
        ans: 1.0,
        memory: 10.0,
        ..Env::default()
    };
    assert_eq!(run("mem-ans", &both), Ok(9.0));
}
