use super::*;
use crate::{Env, evaluate};

fn with(angle: Angle, input: &str) -> Result<f64, CalcError> {
    evaluate(
        input,
        &Env {
            angle,
            ans: 0.0,
            memory: 0.0,
        },
    )
}

fn deg(input: &str) -> Result<f64, CalcError> {
    with(Angle::Degrees, input)
}

fn close(left: f64, right: f64) {
    assert!((left - right).abs() < 1e-12, "{left} != {right}");
}

#[test]
fn trigonometry_in_degrees() {
    close(deg("sin(30)").unwrap(), 0.5);
    close(deg("cos(60)").unwrap(), 0.5);
    close(deg("tan(45)").unwrap(), 1.0);
    close(deg("sin(90)").unwrap(), 1.0);
    close(deg("cos(180)").unwrap(), -1.0);
    close(deg("sin(-30)").unwrap(), -0.5);
}

#[test]
fn exact_zeros_in_degrees() {
    for input in [
        "sin(0)",
        "sin(180)",
        "sin(360)",
        "sin(-180)",
        "sin(1080)",
        "cos(90)",
        "cos(270)",
        "cos(-90)",
        "cos(450)",
        "tan(0)",
        "tan(180)",
        "tan(360)",
    ] {
        assert_eq!(deg(input), Ok(0.0), "{input}");
    }
    assert!(deg("sin(1)").unwrap() > 0.01);
    assert!(deg("cos(89)").unwrap() > 0.01);
}

#[test]
fn the_tangent_is_not_defined_at_a_quarter_turn() {
    for input in ["tan(90)", "tan(270)", "tan(-90)", "tan(450)"] {
        assert_eq!(deg(input), Err(CalcError::Domain), "{input}");
    }
    assert!(deg("tan(89.9)").is_ok());
}

#[test]
fn trigonometry_in_radians() {
    let rad = |input| with(Angle::Radians, input).unwrap();
    close(rad("sin(pi/6)"), 0.5);
    close(rad("cos(pi)"), -1.0);
    close(rad("tan(pi/4)"), 1.0);
    close(rad("sin(1)"), 1.0_f64.sin());
    assert!(rad("sin(pi)").abs() < 1e-15);
    assert!(rad("sin(pi)") != 0.0);
}

#[test]
fn trigonometry_in_gradians() {
    let grad = |input| with(Angle::Gradians, input);
    close(grad("sin(50)").unwrap(), std::f64::consts::FRAC_PI_4.sin());
    assert_eq!(grad("sin(200)"), Ok(0.0));
    assert_eq!(grad("cos(100)"), Ok(0.0));
    assert_eq!(grad("tan(100)"), Err(CalcError::Domain));
    close(grad("cos(0)").unwrap(), 1.0);
    close(grad("atan(1)").unwrap(), 50.0);
}

#[test]
fn inverse_functions_give_the_unit_of_the_mode() {
    close(deg("asin(1)").unwrap(), 90.0);
    close(deg("acos(0)").unwrap(), 90.0);
    close(deg("acos(-1)").unwrap(), 180.0);
    close(deg("atan(1)").unwrap(), 45.0);
    close(
        with(Angle::Radians, "asin(1)").unwrap(),
        std::f64::consts::FRAC_PI_2,
    );
    close(
        with(Angle::Radians, "atan(1)").unwrap(),
        std::f64::consts::FRAC_PI_4,
    );
    close(with(Angle::Gradians, "asin(1)").unwrap(), 100.0);
}

#[test]
fn inverse_domain_edges() {
    assert!(deg("asin(1)").is_ok());
    assert!(deg("asin(-1)").is_ok());
    assert_eq!(deg("asin(1.0001)"), Err(CalcError::Domain));
    assert_eq!(deg("asin(-1.0001)"), Err(CalcError::Domain));
    assert!(deg("acos(1)").is_ok());
    assert!(deg("acos(-1)").is_ok());
    assert_eq!(deg("acos(1.0001)"), Err(CalcError::Domain));
    assert_eq!(deg("acos(-1.0001)"), Err(CalcError::Domain));
    assert!(deg("atan(1e300)").is_ok());
}

#[test]
fn logarithms() {
    close(deg("ln(e)").unwrap(), 1.0);
    close(deg("ln(1)").unwrap(), 0.0);
    close(deg("log(1000)").unwrap(), 3.0);
    close(deg("log(1)").unwrap(), 0.0);
    assert_eq!(deg("ln(0)"), Err(CalcError::Domain));
    assert_eq!(deg("ln(-1)"), Err(CalcError::Domain));
    assert_eq!(deg("log(0)"), Err(CalcError::Domain));
    assert_eq!(deg("log(-1)"), Err(CalcError::Domain));
    assert!(deg("ln(1e-300)").is_ok());
    assert!(deg("log(1e-300)").is_ok());
}

#[test]
fn exponential_and_roots() {
    close(deg("exp(1)").unwrap(), std::f64::consts::E);
    assert_eq!(deg("exp(0)"), Ok(1.0));
    assert_eq!(deg("exp(710)"), Err(CalcError::Overflow));
    assert_eq!(deg("sqrt(16)"), Ok(4.0));
    assert_eq!(deg("sqrt(0)"), Ok(0.0));
    assert_eq!(deg("sqrt(-1)"), Err(CalcError::Domain));
    assert_eq!(deg("cbrt(27)"), Ok(3.0));
    assert_eq!(deg("cbrt(-27)"), Ok(-3.0));
    assert_eq!(deg("abs(-3)"), Ok(3.0));
    assert_eq!(deg("abs(3)"), Ok(3.0));
}

#[test]
fn the_unit_cycles_through_three() {
    assert_eq!(Angle::default(), Angle::Degrees);
    assert_eq!(Angle::Degrees.next(), Angle::Radians);
    assert_eq!(Angle::Radians.next(), Angle::Gradians);
    assert_eq!(Angle::Gradians.next(), Angle::Degrees);
}

#[test]
fn conversions_round_trip() {
    for angle in [Angle::Degrees, Angle::Radians, Angle::Gradians] {
        close(angle.angle_of(angle.to_radians(37.0)), 37.0);
    }
    close(Angle::Degrees.to_radians(180.0), std::f64::consts::PI);
    close(Angle::Gradians.to_radians(200.0), std::f64::consts::PI);
    close(Angle::Degrees.angle_of(std::f64::consts::PI), 180.0);
    close(Angle::Gradians.angle_of(std::f64::consts::PI), 200.0);
}

#[test]
fn radians_have_no_exact_zeros() {
    let cos_half_pi = with(Angle::Radians, "cos(pi/2)").unwrap();
    assert!(cos_half_pi != 0.0 && cos_half_pi.abs() < 1e-15);
    assert_eq!(with(Angle::Radians, "sin(0)"), Ok(0.0));
    assert!(with(Angle::Radians, "tan(pi/2)").unwrap().abs() > 1e15);
}

#[test]
fn the_cosine_zero_of_a_negative_odd_quarter() {
    assert_eq!(deg("cos(-270)"), Ok(0.0));
    assert_eq!(deg("cos(-450)"), Ok(0.0));
    assert_eq!(with(Angle::Gradians, "cos(-100)"), Ok(0.0));
    assert_eq!(with(Angle::Gradians, "cos(300)"), Ok(0.0));
}
