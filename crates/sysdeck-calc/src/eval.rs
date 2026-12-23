//! Tree to number. Every operation checks its own result, so an error names the step that made it.

use crate::ast::{Expr, Op};
use crate::functions;
use crate::{Angle, CalcError, MAX_FACTORIAL};

/// What an expression may refer to besides itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct Env {
    pub angle: Angle,
    /// The last result, for `ans`.
    pub ans: f64,
    /// The number kept in the memory of the calculator, for `mem`.
    pub memory: f64,
}

pub(crate) fn evaluate(expression: &Expr, env: &Env) -> Result<f64, CalcError> {
    match expression {
        Expr::Number(value) => Ok(*value),
        Expr::Pi => Ok(std::f64::consts::PI),
        Expr::E => Ok(std::f64::consts::E),
        Expr::Ans => Ok(env.ans),
        Expr::Memory => Ok(env.memory),
        Expr::Negate(inner) => Ok(-evaluate(inner, env)?),
        Expr::Factorial(inner) => factorial(evaluate(inner, env)?),
        Expr::Call(function, argument) => {
            functions::apply(*function, evaluate(argument, env)?, env.angle)
        }
        Expr::Binary(op, left, right) => binary(*op, evaluate(left, env)?, evaluate(right, env)?),
    }
}

/// A result that is a real, finite number, or the reason it is not.
pub(crate) fn finite(value: f64) -> Result<f64, CalcError> {
    if value.is_nan() {
        Err(CalcError::Domain)
    } else if value.is_infinite() {
        Err(CalcError::Overflow)
    } else {
        Ok(value)
    }
}

fn binary(op: Op, left: f64, right: f64) -> Result<f64, CalcError> {
    match op {
        Op::Add => finite(left + right),
        Op::Sub => finite(left - right),
        Op::Mul => finite(left * right),
        Op::Div if right == 0.0 => Err(CalcError::DivisionByZero),
        Op::Div => finite(left / right),
        Op::Mod if right == 0.0 => Err(CalcError::DivisionByZero),
        Op::Mod => Ok(floored_remainder(left, right)),
        Op::Pow if left == 0.0 && right < 0.0 => Err(CalcError::DivisionByZero),
        Op::Pow => finite(left.powf(right)),
    }
}

/// The remainder takes the sign of the divisor: `-1 mod 5` is `4`, `1 mod -5` is `-4`.
fn floored_remainder(left: f64, right: f64) -> f64 {
    let remainder = left % right;
    if remainder != 0.0 && remainder.is_sign_negative() != right.is_sign_negative() {
        remainder + right
    } else {
        remainder
    }
}

fn factorial(value: f64) -> Result<f64, CalcError> {
    if value.fract() != 0.0 || !(0.0..=f64::from(MAX_FACTORIAL)).contains(&value) {
        return Err(CalcError::FactorialArgument);
    }
    Ok((2..=value as u32).map(f64::from).product())
}

#[cfg(test)]
mod tests;
