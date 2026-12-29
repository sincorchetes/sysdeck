//! Says which step failed: a bare "Permission denied" does not tell opening the card from taking
//! the display.

use std::io;

/// An error mapper that puts the name of the step in front of the error and keeps its kind.
pub fn during(step: &'static str) -> impl FnOnce(io::Error) -> io::Error {
    move |error| io::Error::new(error.kind(), format!("{step}: {error}"))
}

#[cfg(test)]
mod tests;
