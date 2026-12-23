//! What each mistake of an expression says, in the language of the interface. The positions are
//! counted from 1, as a person counts.

use rust_i18n::t;

use crate::CalcError;

pub fn error_text(error: &CalcError) -> String {
    match error {
        CalcError::Empty => t!("err_empty"),
        CalcError::TooLong => t!("err_too_long", limit = crate::MAX_INPUT_CHARS),
        CalcError::TooManyTokens => t!("err_too_many_tokens", limit = crate::MAX_TOKENS),
        CalcError::TooDeep => t!("err_too_deep", limit = crate::MAX_DEPTH),
        CalcError::UnexpectedChar { at } => t!("err_unexpected_char", at = at + 1),
        CalcError::BadNumber { at } => t!("err_bad_number", at = at + 1),
        CalcError::UnexpectedToken { at } => t!("err_unexpected_token", at = at + 1),
        CalcError::UnexpectedEnd => t!("err_unexpected_end"),
        CalcError::UnknownName { name } => t!("err_unknown_name", name = name),
        CalcError::DivisionByZero => t!("err_division_by_zero"),
        CalcError::Domain => t!("err_domain"),
        CalcError::Overflow => t!("err_overflow"),
        CalcError::FactorialArgument => t!("err_factorial", max = crate::MAX_FACTORIAL),
    }
    .into_owned()
}

#[cfg(test)]
mod tests;
