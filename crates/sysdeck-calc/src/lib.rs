//! The arithmetic of the calculator panel: read an expression typed by a person, evaluate it, and
//! show the result. No screen, no D-Bus and no files; the panel only calls [`evaluate`] and
//! [`display`].
//!
//! The text is untrusted: its length, its tokens and its nesting are bounded before anything is
//! allocated for them, and every mistake is a [`CalcError`], never a panic.
//!
//! Grammar, from the loosest to the tightest binding:
//!
//! ```text
//! sum     = product { ("+" | "-") product }
//! product = unary { ("*" | "/" | "mod") unary }
//! unary   = ("-" | "+") unary | power
//! power   = postfix [ "^" unary ]
//! postfix = primary { "!" }
//! primary = number | "pi" | "e" | "ans" | function "(" sum ")" | "(" sum ")"
//! ```
//!
//! So `-2^2` is `-4` (the power binds tighter than the minus) and `(-2)^2` is `4`; `2^-2` is
//! `0.25`; `2^3^2` is `2^9` (the power groups to the right); `2^3!` is `2^6`. There is no implicit
//! multiplication: `2(3)` and `2pi` are mistakes. `mod` has the sign of the divisor.
//!
//! A `.` and a `,` both start the decimals of a number, so a `,` is not free to separate the
//! arguments of a function: every function has one argument (`docs/design/calculator.md`).

mod angle;
mod ast;
mod error;
mod eval;
mod format;
mod functions;
mod lexer;
mod parser;

pub use angle::Angle;
pub use error::CalcError;
pub use eval::Env;
pub use format::{DecimalMark, SIGNIFICANT_DIGITS, display};

/// The longest expression that is read, in characters.
pub const MAX_INPUT_CHARS: usize = 256;
/// The most tokens in an expression.
pub const MAX_TOKENS: usize = 128;
/// How deep parentheses, calls, signs and powers may nest.
pub const MAX_DEPTH: usize = 32;
/// The largest `n` whose factorial fits in an `f64`.
pub const MAX_FACTORIAL: u32 = 170;

/// Reads and evaluates `input`; `env` says the angle unit and what `ans` is.
pub fn evaluate(input: &str, env: &Env) -> Result<f64, CalcError> {
    let tokens = lexer::tokenize(input)?;
    let expression = parser::parse(&tokens)?;
    eval::evaluate(&expression, env)
}
