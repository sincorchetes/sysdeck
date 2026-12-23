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
fn the_result_of_enter_stays_in_sight_with_the_line_empty() {
    let calculator = entered("2+3");
    assert_eq!(calculator.on_show(), Some("5"));
    assert_eq!(calculator.input(), "");
}

#[test]
fn enter_on_an_empty_line_leaves_the_result_where_it_is() {
    let mut calculator = entered("2+3");
    calculator.submit();
    calculator.submit();
    assert_eq!(calculator.on_show(), Some("5"));
}

#[test]
fn nothing_is_in_sight_before_a_result_and_enter_on_nothing_makes_none() {
    let mut calculator = calculator();
    assert_eq!(calculator.on_show(), None);
    calculator.submit();
    assert_eq!(calculator.on_show(), None);
}

#[test]
fn any_other_key_takes_the_result_out_of_sight() {
    let keys: [fn(&mut Calculator); 7] = [
        |c| c.type_char('1'),
        Calculator::backspace,
        Calculator::clear_line,
        Calculator::escape,
        Calculator::older,
        Calculator::newer,
        Calculator::copy,
    ];
    for key in keys {
        let mut calculator = entered("2+3");
        key(&mut calculator);
        assert_eq!(calculator.on_show(), None);
    }
}

#[test]
fn a_new_result_takes_the_place_of_the_old_one_and_a_mistake_leaves_none() {
    let mut calculator = entered("2+3");
    type_in(&mut calculator, "7*6");
    calculator.submit();
    assert_eq!(calculator.on_show(), Some("42"));
    type_in(&mut calculator, "1/0");
    calculator.submit();
    assert_eq!(calculator.on_show(), None);
    assert!(calculator.error().is_some());
}

#[test]
fn an_operator_on_an_empty_line_goes_on_from_the_last_result() {
    for sign in ['+', '*', '/', '^', '×', '÷', '!'] {
        let mut calculator = entered("3+2");
        calculator.type_char(sign);
        assert_eq!(calculator.input(), format!("ans{sign}"), "{sign}");
    }
}

#[test]
fn the_continued_line_is_calculated_with_the_last_result() {
    let mut calculator = entered("6*7");
    type_in(&mut calculator, "+2");
    assert_eq!(calculator.input(), "ans+2");
    assert_eq!(calculator.live().as_deref(), Some("44"));
    let mut factorial = entered("3+2");
    factorial.type_char('!');
    assert_eq!(factorial.live().as_deref(), Some("120"));
}

#[test]
fn a_sign_that_can_start_a_number_or_a_line_with_text_is_left_alone() {
    let mut calculator = entered("3+2");
    calculator.type_char('-');
    assert_eq!(calculator.input(), "-");
    calculator.type_char('+');
    assert_eq!(calculator.input(), "-+");
    let mut other = entered("3+2");
    other.type_char('7');
    other.type_char('+');
    assert_eq!(other.input(), "7+");
}

#[test]
fn with_no_result_yet_an_operator_has_nothing_to_go_on_from() {
    let mut calculator = calculator();
    calculator.type_char('+');
    assert_eq!(calculator.input(), "+");
}

#[test]
fn what_a_key_that_is_not_text_does_stays_out_of_the_line() {
    let mut calculator = entered("3+2");
    calculator.type_char('\n');
    assert_eq!(calculator.input(), "");
}
