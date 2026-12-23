use super::*;

fn calculator() -> Calculator {
    Calculator::new(DecimalMark::Dot)
}

fn type_in(calculator: &mut Calculator, text: &str) {
    text.chars().for_each(|c| calculator.type_char(c));
}

fn entered(text: &str) -> Calculator {
    let mut calculator = calculator();
    type_in(&mut calculator, text);
    calculator.submit();
    calculator
}

#[test]
fn what_is_typed_is_calculated_as_it_goes_and_enter_keeps_it() {
    let mut calculator = calculator();
    assert_eq!(calculator.live(), None);
    type_in(&mut calculator, "2+3*4");
    assert_eq!(calculator.input(), "2+3*4");
    assert_eq!(calculator.live().as_deref(), Some("14"));
    calculator.submit();
    assert_eq!(calculator.input(), "");
    assert_eq!(calculator.live(), None);
    let newest = calculator.history().back(0).unwrap();
    assert_eq!(
        (newest.expression.as_str(), newest.shown.as_str()),
        ("2+3*4", "14")
    );
    assert_eq!(calculator.error(), None);
}

#[test]
fn half_an_expression_has_no_result_yet_and_no_complaint() {
    let mut calculator = calculator();
    type_in(&mut calculator, "2+");
    assert_eq!(calculator.live(), None);
    assert_eq!(calculator.error(), None);
    type_in(&mut calculator, "   ");
    assert_eq!(calculator.live(), None);
}

#[test]
fn a_mistake_is_said_on_enter_and_the_line_stays_to_be_mended() {
    let mut calculator = calculator();
    type_in(&mut calculator, "1/0");
    calculator.submit();
    assert_eq!(calculator.error(), Some(&CalcError::DivisionByZero));
    assert_eq!(calculator.input(), "1/0");
    assert!(calculator.history().is_empty());
    calculator.backspace();
    assert_eq!(calculator.error(), None);
    type_in(&mut calculator, "2");
    calculator.submit();
    assert_eq!(calculator.history().back(0).unwrap().shown, "0.5");
    assert_eq!(calculator.error(), None);
}

#[test]
fn each_kind_of_mistake_reaches_the_panel() {
    for (text, error) in [
        ("sqrt(-1)", CalcError::Domain),
        ("10^400", CalcError::Overflow),
        ("171!", CalcError::FactorialArgument),
        ("foo", CalcError::UnknownName { name: "foo".into() }),
        ("2 3", CalcError::UnexpectedToken { at: 2 }),
        ("(1", CalcError::UnexpectedEnd),
        ("2 # 3", CalcError::UnexpectedChar { at: 2 }),
    ] {
        assert_eq!(entered(text).error(), Some(&error), "{text}");
    }
}

#[test]
fn enter_on_an_empty_line_does_nothing() {
    for text in ["", "   "] {
        let calculator = entered(text);
        assert_eq!(calculator.error(), None);
        assert!(calculator.history().is_empty());
    }
}

#[test]
fn ans_is_the_last_result_and_a_mistake_does_not_change_it() {
    let mut calculator = entered("6*7");
    type_in(&mut calculator, "ans/2");
    assert_eq!(calculator.live().as_deref(), Some("21"));
    calculator.submit();
    type_in(&mut calculator, "1/0");
    calculator.submit();
    calculator.clear_line();
    type_in(&mut calculator, "ans");
    assert_eq!(calculator.live().as_deref(), Some("21"));
}

#[test]
fn the_decimal_mark_follows_the_language_and_both_marks_are_read() {
    let mut calculator = Calculator::new(DecimalMark::Comma);
    type_in(&mut calculator, "1,5+1.25");
    assert_eq!(calculator.live().as_deref(), Some("2,75"));
    calculator.submit();
    assert_eq!(calculator.history().back(0).unwrap().shown, "2,75");
}

#[test]
fn the_line_has_a_limit_and_takes_no_control_characters() {
    let mut calculator = calculator();
    for _ in 0..MAX_INPUT_CHARS + 20 {
        calculator.type_char('1');
    }
    assert_eq!(calculator.input().chars().count(), MAX_INPUT_CHARS);
    calculator.type_char('1');
    assert_eq!(calculator.input().chars().count(), MAX_INPUT_CHARS);
    let mut calculator = self::calculator();
    for c in ['\u{0}', '\n', '\t', '\u{7f}'] {
        calculator.type_char(c);
    }
    assert_eq!(calculator.input(), "");
    calculator.type_char('π');
    assert_eq!(calculator.input(), "π");
}

#[test]
fn the_line_is_edited_at_its_end() {
    let mut calculator = calculator();
    type_in(&mut calculator, "123");
    calculator.backspace();
    assert_eq!(calculator.input(), "12");
    calculator.backspace();
    calculator.backspace();
    calculator.backspace();
    assert_eq!(calculator.input(), "");
    type_in(&mut calculator, "9");
    calculator.clear_line();
    assert_eq!(calculator.input(), "");
}

#[test]
fn escape_clears_the_line_and_only_with_an_empty_one_asks_to_go_back() {
    let mut calculator = calculator();
    type_in(&mut calculator, "9");
    calculator.escape();
    assert_eq!(calculator.input(), "");
    assert!(!calculator.take_release());
    calculator.escape();
    assert!(calculator.take_release());
    assert!(!calculator.take_release());
}

#[test]
fn the_arrows_walk_the_history_and_end_in_an_empty_line() {
    let mut calculator = calculator();
    for text in ["1+1", "2+2", "3+3"] {
        type_in(&mut calculator, text);
        calculator.submit();
    }
    calculator.newer();
    assert_eq!(calculator.input(), "");
    calculator.older();
    assert_eq!(calculator.input(), "3+3");
    calculator.older();
    assert_eq!(calculator.input(), "2+2");
    calculator.older();
    assert_eq!(calculator.input(), "1+1");
    calculator.older();
    assert_eq!(calculator.input(), "1+1", "the oldest stays");
    calculator.newer();
    assert_eq!(calculator.input(), "2+2");
    calculator.newer();
    assert_eq!(calculator.input(), "3+3");
    calculator.newer();
    assert_eq!(calculator.input(), "");
    calculator.newer();
    assert_eq!(calculator.input(), "");
}

#[test]
fn typing_after_a_recall_starts_from_the_recalled_line_and_forgets_the_walk() {
    let mut calculator = entered("1+1");
    type_in(&mut calculator, "2+2");
    calculator.submit();
    calculator.older();
    calculator.type_char('0');
    assert_eq!(calculator.input(), "2+20");
    calculator.older();
    assert_eq!(
        calculator.input(),
        "2+2",
        "the walk starts again from the newest"
    );
}

#[test]
fn an_empty_history_has_nothing_to_recall() {
    let mut calculator = calculator();
    type_in(&mut calculator, "7");
    calculator.older();
    assert_eq!(calculator.input(), "7");
}

#[test]
fn copy_takes_the_result_on_the_line_or_else_the_last_one() {
    let mut calculator = calculator();
    calculator.copy();
    assert_eq!(calculator.take_copy(), None);
    assert_eq!(calculator.copied(), None);
    type_in(&mut calculator, "6*7");
    calculator.submit();
    type_in(&mut calculator, "1+1");
    calculator.copy();
    assert_eq!(calculator.copied(), Some("2"));
    assert_eq!(calculator.take_copy().as_deref(), Some("2"));
    assert_eq!(calculator.take_copy(), None);
    calculator.clear_line();
    assert_eq!(calculator.copied(), None);
    calculator.copy();
    assert_eq!(calculator.take_copy().as_deref(), Some("42"));
}

#[test]
fn what_was_said_is_not_said_after_the_next_key() {
    let mut calculator = entered("1/0");
    assert!(calculator.error().is_some());
    calculator.type_char('1');
    assert_eq!(calculator.error(), None);
    calculator.clear_line();
    type_in(&mut calculator, "5");
    calculator.copy();
    assert!(calculator.copied().is_some());
    calculator.type_char('0');
    assert_eq!(calculator.copied(), None);
}

#[test]
fn the_history_is_bounded() {
    let mut calculator = calculator();
    for n in 0..crate::history::MAX_ENTRIES + 5 {
        type_in(&mut calculator, &n.to_string());
        calculator.submit();
    }
    assert_eq!(
        calculator.history().iter().count(),
        crate::history::MAX_ENTRIES
    );
}
