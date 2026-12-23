use super::*;
use crate::ast::Expr::{Binary, Call, Factorial, Negate, Number};
use crate::lexer::tokenize;

fn tree(input: &str) -> Result<Expr, CalcError> {
    parse(&tokenize(input)?)
}

fn n(value: f64) -> Box<Expr> {
    Box::new(Number(value))
}

fn b(expression: Expr) -> Box<Expr> {
    Box::new(expression)
}

#[test]
fn product_binds_tighter_than_sum() {
    assert_eq!(
        tree("1+2*3"),
        Ok(Binary(Op::Add, n(1.0), b(Binary(Op::Mul, n(2.0), n(3.0)))))
    );
}

#[test]
fn sums_and_products_group_to_the_left() {
    assert_eq!(
        tree("8-3-2"),
        Ok(Binary(Op::Sub, b(Binary(Op::Sub, n(8.0), n(3.0))), n(2.0)))
    );
    assert_eq!(
        tree("8/4/2"),
        Ok(Binary(Op::Div, b(Binary(Op::Div, n(8.0), n(4.0))), n(2.0)))
    );
    assert_eq!(
        tree("8 mod 5 * 2"),
        Ok(Binary(Op::Mul, b(Binary(Op::Mod, n(8.0), n(5.0))), n(2.0)))
    );
}

#[test]
fn the_power_binds_tighter_than_the_minus() {
    assert_eq!(tree("-2^2"), Ok(Negate(b(Binary(Op::Pow, n(2.0), n(2.0))))));
    assert_eq!(
        tree("(-2)^2"),
        Ok(Binary(Op::Pow, b(Negate(n(2.0))), n(2.0)))
    );
}

#[test]
fn the_exponent_may_have_a_sign_and_groups_to_the_right() {
    assert_eq!(tree("2^-2"), Ok(Binary(Op::Pow, n(2.0), b(Negate(n(2.0))))));
    assert_eq!(
        tree("2^3^2"),
        Ok(Binary(Op::Pow, n(2.0), b(Binary(Op::Pow, n(3.0), n(2.0)))))
    );
}

#[test]
fn the_factorial_binds_tighter_than_the_power() {
    assert_eq!(
        tree("2^3!"),
        Ok(Binary(Op::Pow, n(2.0), b(Factorial(n(3.0)))))
    );
    assert_eq!(tree("3!!"), Ok(Factorial(b(Factorial(n(3.0))))));
    assert_eq!(tree("-3!"), Ok(Negate(b(Factorial(n(3.0))))));
}

#[test]
fn a_plus_sign_changes_nothing() {
    assert_eq!(tree("+5"), Ok(Number(5.0)));
    assert_eq!(tree("+-5"), Ok(Negate(n(5.0))));
    assert_eq!(tree("1++2"), Ok(Binary(Op::Add, n(1.0), n(2.0))));
    assert_eq!(tree("1--2"), Ok(Binary(Op::Sub, n(1.0), b(Negate(n(2.0))))));
}

#[test]
fn constants_and_calls() {
    assert_eq!(tree("pi"), Ok(Expr::Pi));
    assert_eq!(tree("π"), Ok(Expr::Pi));
    assert_eq!(tree("E"), Ok(Expr::E));
    assert_eq!(tree("ans"), Ok(Expr::Ans));
    assert_eq!(tree("sqrt(4)"), Ok(Call(Function::Sqrt, n(4.0))));
    assert_eq!(
        tree("abs(-1+2)"),
        Ok(Call(
            Function::Abs,
            b(Binary(Op::Add, b(Negate(n(1.0))), n(2.0)))
        ))
    );
    assert_eq!(
        tree("sin(cos(0))"),
        Ok(Call(Function::Sin, b(Call(Function::Cos, n(0.0)))))
    );
}

#[test]
fn every_function_name_is_known() {
    for name in [
        "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "exp", "sqrt", "cbrt", "abs",
    ] {
        assert!(
            matches!(tree(&format!("{name}(1)")), Ok(Call(_, _))),
            "{name}"
        );
    }
}

#[test]
fn empty_input() {
    assert_eq!(tree(""), Err(CalcError::Empty));
    assert_eq!(tree("   "), Err(CalcError::Empty));
}

#[test]
fn incomplete_expressions_end_early() {
    for input in ["1+", "(", "(1", "sin(", "sin(1", "2*", "-", "2^", "sin"] {
        assert_eq!(tree(input), Err(CalcError::UnexpectedEnd), "{input}");
    }
}

#[test]
fn misplaced_tokens_say_where() {
    assert_eq!(tree("1 2"), Err(CalcError::UnexpectedToken { at: 2 }));
    assert_eq!(tree("1)"), Err(CalcError::UnexpectedToken { at: 1 }));
    assert_eq!(tree("*1"), Err(CalcError::UnexpectedToken { at: 0 }));
    assert_eq!(tree("1+*2"), Err(CalcError::UnexpectedToken { at: 2 }));
    assert_eq!(tree("()"), Err(CalcError::UnexpectedToken { at: 1 }));
    assert_eq!(tree("(1 2)"), Err(CalcError::UnexpectedToken { at: 3 }));
    assert_eq!(tree("sin 1"), Err(CalcError::UnexpectedToken { at: 4 }));
    assert_eq!(tree("sin(1 2)"), Err(CalcError::UnexpectedToken { at: 6 }));
    assert_eq!(tree("1 mod"), Err(CalcError::UnexpectedEnd));
    assert_eq!(tree("mod 2"), Err(CalcError::UnexpectedToken { at: 0 }));
    assert_eq!(tree("1 + mod"), Err(CalcError::UnexpectedToken { at: 4 }));
}

#[test]
fn there_is_no_implicit_multiplication() {
    assert!(tree("2(3)").is_err());
    assert!(tree("2pi").is_err());
    assert!(tree("(1)(2)").is_err());
    assert!(tree("pi pi").is_err());
}

#[test]
fn unknown_names_are_cut_short() {
    assert_eq!(
        tree("foo"),
        Err(CalcError::UnknownName { name: "foo".into() })
    );
    let long = "x".repeat(40);
    assert_eq!(
        tree(&long),
        Err(CalcError::UnknownName {
            name: "x".repeat(16)
        })
    );
}

#[test]
fn nesting_has_a_limit_for_each_way_of_nesting() {
    let limit = MAX_DEPTH;
    let ok_parens = format!("{}1{}", "(".repeat(limit), ")".repeat(limit));
    assert!(tree(&ok_parens).is_ok());
    let deep = format!("{}1{}", "(".repeat(limit + 1), ")".repeat(limit + 1));
    assert_eq!(tree(&deep), Err(CalcError::TooDeep));
    assert!(tree(&format!("{}1", "-".repeat(limit))).is_ok());
    assert_eq!(
        tree(&format!("{}1", "-".repeat(limit + 1))),
        Err(CalcError::TooDeep)
    );
    assert!(tree(&format!("1{}", "^1".repeat(limit))).is_ok());
    assert_eq!(
        tree(&format!("1{}", "^1".repeat(limit + 1))),
        Err(CalcError::TooDeep)
    );
    let calls = format!("{}1{}", "abs(".repeat(limit), ")".repeat(limit));
    assert!(tree(&calls).is_ok());
    let too_many = format!("{}1{}", "abs(".repeat(limit + 1), ")".repeat(limit + 1));
    assert_eq!(tree(&too_many), Err(CalcError::TooDeep));
}

#[test]
fn long_flat_expressions_are_not_deep() {
    let flat = format!("1{}", "+1".repeat(60));
    assert!(tree(&flat).is_ok());
}

#[test]
fn only_mod_is_a_word_between_operands() {
    assert_eq!(tree("1 foo 2"), Err(CalcError::UnexpectedToken { at: 2 }));
    assert_eq!(tree("1 pi 2"), Err(CalcError::UnexpectedToken { at: 2 }));
    assert_eq!(tree("1 sin 2"), Err(CalcError::UnexpectedToken { at: 2 }));
    assert!(tree("1 mod 2").is_ok());
}

#[test]
fn a_chain_of_plus_signs_counts_its_depth() {
    assert_eq!(
        tree(&format!("{}1", "+".repeat(MAX_DEPTH))),
        Ok(Number(1.0))
    );
    assert_eq!(
        tree(&format!("{}1", "+".repeat(MAX_DEPTH + 1))),
        Err(CalcError::TooDeep)
    );
    assert_eq!(
        tree(&format!("{}1", "+-".repeat(MAX_DEPTH))),
        Err(CalcError::TooDeep)
    );
}

#[test]
fn the_memory_is_a_name_like_ans() {
    assert_eq!(tree("mem"), Ok(Expr::Memory));
    assert_eq!(tree("MEM"), Ok(Expr::Memory));
    assert_eq!(tree("mem+1"), Ok(Binary(Op::Add, b(Expr::Memory), n(1.0))));
    assert!(tree("mem(1)").is_err());
}
