//! What is asked: a few words, all of which must be found. It is bounded before it is used, and it
//! is only ever compared with names: it is not a pattern, a command or a path that is opened.

use std::fmt;

/// The longest question, in bytes.
pub const MAX_QUERY_BYTES: usize = 256;
/// The most words in a question.
pub const MAX_WORDS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// Nothing, or only blanks: there is nothing to look for, and no list is made of it.
    Empty,
    /// Longer than [`MAX_QUERY_BYTES`].
    TooLong,
    /// More than [`MAX_WORDS`] words.
    TooManyWords,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "there is nothing to look for",
            Self::TooLong => "the question is too long",
            Self::TooManyWords => "the question has too many words",
        })
    }
}

impl std::error::Error for QueryError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    /// In lower case, none empty, at most [`MAX_WORDS`].
    words: Vec<String>,
}

impl Query {
    /// The words of `text`, which are the runs of what is not a blank.
    pub fn parse(text: &str) -> Result<Self, QueryError> {
        if text.len() > MAX_QUERY_BYTES {
            return Err(QueryError::TooLong);
        }
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Err(QueryError::Empty);
        }
        if words.len() > MAX_WORDS {
            return Err(QueryError::TooManyWords);
        }
        Ok(Self { words })
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }
}

#[cfg(test)]
mod tests;
