/// Why an expression has no value. The panel turns each one into a sentence of its catalogs, so
/// there is no text here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalcError {
    /// Nothing but blanks.
    Empty,
    /// More than [`crate::MAX_INPUT_CHARS`] characters.
    TooLong,
    /// More than [`crate::MAX_TOKENS`] tokens.
    TooManyTokens,
    /// Nested deeper than [`crate::MAX_DEPTH`].
    TooDeep,
    /// A character that is not part of the language, at this position (in characters).
    UnexpectedChar {
        at: usize,
    },
    /// A number that does not fit in an `f64`.
    BadNumber {
        at: usize,
    },
    /// A token that cannot be here.
    UnexpectedToken {
        at: usize,
    },
    /// The expression stops before it is complete.
    UnexpectedEnd,
    /// A word that is neither a function nor a constant; at most 16 characters of it.
    UnknownName {
        name: String,
    },
    DivisionByZero,
    /// A value outside the domain of the operation (`sqrt(-1)`, `ln(0)`, `asin(2)`, `tan(90)`).
    Domain,
    /// A result too big for an `f64`.
    Overflow,
    /// A factorial of something that is not a whole number from 0 to [`crate::MAX_FACTORIAL`].
    FactorialArgument,
}
