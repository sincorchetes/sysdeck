//! Text to tokens. Everything is bounded here, so the parser only sees a short, plain list.

use crate::{CalcError, MAX_INPUT_CHARS, MAX_TOKENS};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
    Number(f64),
    /// A run of letters, lowercased: a function, a constant or `mod`.
    Word(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Bang,
    Open,
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spanned {
    pub(crate) token: Token,
    /// Where it starts, in characters.
    pub(crate) at: usize,
}

pub(crate) fn tokenize(input: &str) -> Result<Vec<Spanned>, CalcError> {
    let chars: Vec<char> = input.chars().take(MAX_INPUT_CHARS + 1).collect();
    if chars.len() > MAX_INPUT_CHARS {
        return Err(CalcError::TooLong);
    }
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        if c.is_whitespace() {
            at += 1;
            continue;
        }
        if tokens.len() == MAX_TOKENS {
            return Err(CalcError::TooManyTokens);
        }
        let starts_number = c.is_ascii_digit()
            || (is_mark(c) && chars.get(at + 1).is_some_and(char::is_ascii_digit));
        let (token, end) = if starts_number {
            number(&chars, at)?
        } else if is_letter(c) {
            word(&chars, at)
        } else {
            (symbol(c).ok_or(CalcError::UnexpectedChar { at })?, at + 1)
        };
        tokens.push(Spanned { token, at });
        at = end;
    }
    Ok(tokens)
}

fn is_mark(c: char) -> bool {
    c == '.' || c == ','
}

fn is_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || c == 'π'
}

fn symbol(c: char) -> Option<Token> {
    Some(match c {
        '+' => Token::Plus,
        '-' | '−' => Token::Minus,
        '*' | '×' => Token::Star,
        '/' | '÷' => Token::Slash,
        '^' => Token::Caret,
        '!' => Token::Bang,
        '(' => Token::Open,
        ')' => Token::Close,
        _ => return None,
    })
}

fn word(chars: &[char], start: usize) -> (Token, usize) {
    let end = run(chars, start, is_letter);
    let text = chars[start..end].iter().collect::<String>().to_lowercase();
    (Token::Word(text), end)
}

/// The index where the run of characters that satisfy `keep` ends.
fn run(chars: &[char], start: usize, keep: fn(char) -> bool) -> usize {
    let length = chars[start..].iter().take_while(|&&c| keep(c)).count();
    start + length
}

/// `12`, `1.5`, `1,5`, `.5`, `5.`, `1e3`, `2.5E-3`. An `e` that is not followed by digits is not
/// an exponent: it is the constant, and the parser will say it is out of place.
fn number(chars: &[char], start: usize) -> Result<(Token, usize), CalcError> {
    let mut text = String::new();
    let mut end = run(chars, start, |c| c.is_ascii_digit());
    text.extend(&chars[start..end]);
    if chars.get(end).copied().is_some_and(is_mark) {
        text.push('.');
        let fraction_start = end + 1;
        end = run(chars, fraction_start, |c| c.is_ascii_digit());
        text.extend(&chars[fraction_start..end]);
    }
    if let Some(exponent_end) = exponent(chars, end) {
        text.extend(&chars[end..exponent_end]);
        end = exponent_end;
    }
    let value = text
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or(CalcError::BadNumber { at: start })?;
    Ok((Token::Number(value), end))
}

/// Where an exponent that starts at `at` ends, if there is one.
fn exponent(chars: &[char], at: usize) -> Option<usize> {
    if !matches!(chars.get(at), Some('e' | 'E')) {
        return None;
    }
    let digits_at = if matches!(chars.get(at + 1), Some('+' | '-')) {
        at + 2
    } else {
        at + 1
    };
    let end = run(chars, digits_at, |c| c.is_ascii_digit());
    (end > digits_at).then_some(end)
}

#[cfg(test)]
mod tests;
