//! The functions of the scientific view, each with one argument.

use crate::ast::Function;
use crate::eval::finite;
use crate::{Angle, CalcError};

pub(crate) fn apply(function: Function, x: f64, angle: Angle) -> Result<f64, CalcError> {
    match function {
        Function::Sin if angle.sine_is_zero(x) => Ok(0.0),
        Function::Sin => finite(angle.to_radians(x).sin()),
        Function::Cos if angle.cosine_is_zero(x) => Ok(0.0),
        Function::Cos => finite(angle.to_radians(x).cos()),
        Function::Tan if angle.sine_is_zero(x) => Ok(0.0),
        Function::Tan if angle.cosine_is_zero(x) => Err(CalcError::Domain),
        Function::Tan => finite(angle.to_radians(x).tan()),
        Function::Asin if x.abs() > 1.0 => Err(CalcError::Domain),
        Function::Asin => Ok(angle.angle_of(x.asin())),
        Function::Acos if x.abs() > 1.0 => Err(CalcError::Domain),
        Function::Acos => Ok(angle.angle_of(x.acos())),
        Function::Atan => Ok(angle.angle_of(x.atan())),
        Function::Ln if x <= 0.0 => Err(CalcError::Domain),
        Function::Ln => Ok(x.ln()),
        Function::Log if x <= 0.0 => Err(CalcError::Domain),
        Function::Log => Ok(x.log10()),
        Function::Exp => finite(x.exp()),
        Function::Sqrt if x < 0.0 => Err(CalcError::Domain),
        Function::Sqrt => Ok(x.sqrt()),
        Function::Cbrt => Ok(x.cbrt()),
        Function::Abs => Ok(x.abs()),
    }
}

#[cfg(test)]
mod tests;
