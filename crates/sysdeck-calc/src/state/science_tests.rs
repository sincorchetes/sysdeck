use super::*;
use crate::DecimalMark;

fn calculator() -> Calculator {
    Calculator::new(DecimalMark::Dot)
}

fn type_in(calculator: &mut Calculator, text: &str) {
    text.chars().for_each(|c| calculator.type_char(c));
}

fn calculate(calculator: &mut Calculator, text: &str) {
    type_in(calculator, text);
    calculator.submit();
}

#[test]
fn the_calculator_starts_basic_in_degrees_with_an_empty_memory() {
    let calculator = calculator();
    assert_eq!(calculator.view(), View::Basic);
    assert_eq!(calculator.angle(), Angle::Degrees);
    assert_eq!(calculator.memory_shown(), None);
    assert_eq!(calculator.bases(), None);
}

#[test]
fn the_view_goes_back_and_forth_and_loses_nothing() {
    assert_eq!(View::Basic.toggled(), View::Scientific);
    assert_eq!(View::Scientific.toggled(), View::Basic);
    let mut calculator = calculator();
    calculate(&mut calculator, "2+2");
    type_in(&mut calculator, "9");
    calculator.toggle_view();
    assert_eq!(calculator.view(), View::Scientific);
    assert_eq!(calculator.input(), "9");
    assert_eq!(calculator.history().iter().count(), 1);
    calculator.toggle_view();
    assert_eq!(calculator.view(), View::Basic);
}

#[test]
fn the_unit_of_the_angles_changes_what_the_trigonometry_gives() {
    let mut calculator = calculator();
    type_in(&mut calculator, "sin(90)");
    assert_eq!(calculator.live().as_deref(), Some("1"));
    calculator.cycle_angle();
    assert_eq!(calculator.angle(), Angle::Radians);
    assert_eq!(calculator.live().as_deref(), Some("0.893996663601"));
    calculator.cycle_angle();
    assert_eq!(calculator.angle(), Angle::Gradians);
    assert_eq!(calculator.live().as_deref(), Some("0.987688340595"));
    calculator.cycle_angle();
    assert_eq!(calculator.angle(), Angle::Degrees);
    assert_eq!(calculator.live().as_deref(), Some("1"));
}

#[test]
fn the_memory_adds_subtracts_and_is_read_with_mem() {
    let mut calculator = calculator();
    type_in(&mut calculator, "5*2");
    calculator.memory_add();
    assert_eq!(calculator.memory_shown().as_deref(), Some("10"));
    calculator.clear_line();
    type_in(&mut calculator, "3");
    calculator.memory_add();
    assert_eq!(calculator.memory_shown().as_deref(), Some("13"));
    calculator.memory_subtract();
    assert_eq!(calculator.memory_shown().as_deref(), Some("10"));
    calculator.clear_line();
    type_in(&mut calculator, "mem*2");
    assert_eq!(calculator.live().as_deref(), Some("20"));
    calculator.memory_clear();
    assert_eq!(calculator.memory_shown(), None);
    assert_eq!(calculator.live().as_deref(), Some("0"));
}

#[test]
fn with_an_empty_line_the_memory_takes_the_last_result() {
    let mut calculator = calculator();
    calculate(&mut calculator, "6*7");
    calculator.memory_add();
    assert_eq!(calculator.memory_shown().as_deref(), Some("42"));
    calculator.memory_subtract();
    calculator.memory_subtract();
    assert_eq!(calculator.memory_shown().as_deref(), Some("-42"));
}

#[test]
fn a_line_with_no_result_adds_the_last_one_and_not_the_half_expression() {
    let mut calculator = calculator();
    calculate(&mut calculator, "10");
    type_in(&mut calculator, "2+");
    calculator.memory_add();
    assert_eq!(calculator.memory_shown().as_deref(), Some("10"));
}

#[test]
fn the_memory_that_would_not_fit_is_a_mistake_and_stays_as_it_was() {
    let mut calculator = calculator();
    type_in(&mut calculator, "1e308");
    calculator.memory_add();
    calculator.memory_add();
    assert_eq!(calculator.error(), Some(&CalcError::Overflow));
    assert_eq!(calculator.memory_shown().as_deref(), Some("1e308"));
    calculator.memory_clear();
    assert_eq!(calculator.error(), None);
}

#[test]
fn the_memory_is_shown_with_the_mark_of_the_language() {
    let mut calculator = Calculator::new(DecimalMark::Comma);
    type_in(&mut calculator, "2.5");
    calculator.memory_add();
    assert_eq!(calculator.memory_shown().as_deref(), Some("2,5"));
}

#[test]
fn a_whole_result_is_told_in_the_bases_and_a_fraction_is_not() {
    let mut calculator = calculator();
    type_in(&mut calculator, "255");
    let radix = calculator.bases().unwrap();
    assert_eq!((radix.hex.as_str(), radix.oct.as_str()), ("0xFF", "0o377"));
    calculator.clear_line();
    type_in(&mut calculator, "1/4");
    assert_eq!(calculator.bases(), None);
    calculator.clear_line();
    type_in(&mut calculator, "1+");
    assert_eq!(calculator.bases(), None);
}

#[test]
fn with_an_empty_line_the_bases_are_those_of_the_last_result_if_there_is_one() {
    let mut calculator = calculator();
    assert_eq!(calculator.bases(), None);
    calculate(&mut calculator, "16");
    assert_eq!(calculator.bases().unwrap().hex, "0x10");
    type_in(&mut calculator, "1/4");
    assert_eq!(
        calculator.bases(),
        None,
        "the line says more than the last result"
    );
    calculator.clear_line();
    type_in(&mut calculator, "  ");
    assert_eq!(calculator.bases().unwrap().hex, "0x10");
}
