//! Tokens to a tree, by recursive descent. The grammar is in the crate docs.

use crate::ast::{Expr, Function, Op};
use crate::lexer::{Spanned, Token};
use crate::{CalcError, MAX_DEPTH};

pub(crate) fn parse(tokens: &[Spanned]) -> Result<Expr, CalcError> {
    if tokens.is_empty() {
        return Err(CalcError::Empty);
    }
    let mut parser = Parser { tokens, next: 0 };
    let expression = parser.sum(0)?;
    match tokens.get(parser.next) {
        Some(left_over) => Err(CalcError::UnexpectedToken { at: left_over.at }),
        None => Ok(expression),
    }
}

struct Parser<'a> {
    tokens: &'a [Spanned],
    next: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.next).map(|spanned| &spanned.token)
    }

    fn take(&mut self) -> Option<&Spanned> {
        let spanned = self.tokens.get(self.next);
        self.next += 1;
        spanned
    }

    fn expect(&mut self, wanted: &Token) -> Result<(), CalcError> {
        match self.take() {
            Some(spanned) if spanned.token == *wanted => Ok(()),
            Some(spanned) => Err(CalcError::UnexpectedToken { at: spanned.at }),
            None => Err(CalcError::UnexpectedEnd),
        }
    }

    fn sum(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let mut left = self.product(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Plus) => Op::Add,
                Some(Token::Minus) => Op::Sub,
                _ => return Ok(left),
            };
            self.next += 1;
            let right = self.product(depth)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn product(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let mut left = self.unary(depth)?;
        loop {
            let op = match self.peek() {
                Some(Token::Star) => Op::Mul,
                Some(Token::Slash) => Op::Div,
                Some(Token::Word(word)) if word == "mod" => Op::Mod,
                _ => return Ok(left),
            };
            self.next += 1;
            let right = self.unary(depth)?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn unary(&mut self, depth: usize) -> Result<Expr, CalcError> {
        if depth > MAX_DEPTH {
            return Err(CalcError::TooDeep);
        }
        match self.peek() {
            Some(Token::Minus) => {
                self.next += 1;
                Ok(Expr::Negate(Box::new(self.unary(depth + 1)?)))
            }
            Some(Token::Plus) => {
                self.next += 1;
                self.unary(depth + 1)
            }
            _ => self.power(depth),
        }
    }

    fn power(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let base = self.postfix(depth)?;
        if self.peek() != Some(&Token::Caret) {
            return Ok(base);
        }
        self.next += 1;
        let exponent = self.unary(depth + 1)?;
        Ok(Expr::Binary(Op::Pow, Box::new(base), Box::new(exponent)))
    }

    fn postfix(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let mut expression = self.primary(depth)?;
        while self.peek() == Some(&Token::Bang) {
            self.next += 1;
            expression = Expr::Factorial(Box::new(expression));
        }
        Ok(expression)
    }

    fn primary(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let Some(spanned) = self.take() else {
            return Err(CalcError::UnexpectedEnd);
        };
        let at = spanned.at;
        match spanned.token.clone() {
            Token::Number(value) => Ok(Expr::Number(value)),
            Token::Open => self.group(depth),
            Token::Word(word) => self.named(&word, at, depth),
            _ => Err(CalcError::UnexpectedToken { at }),
        }
    }

    /// What follows an opening parenthesis, up to and including the closing one.
    fn group(&mut self, depth: usize) -> Result<Expr, CalcError> {
        let inner = self.sum(depth + 1)?;
        self.expect(&Token::Close)?;
        Ok(inner)
    }

    fn named(&mut self, word: &str, at: usize, depth: usize) -> Result<Expr, CalcError> {
        match word {
            "pi" | "π" => Ok(Expr::Pi),
            "e" => Ok(Expr::E),
            "ans" => Ok(Expr::Ans),
            "mem" => Ok(Expr::Memory),
            "mod" => Err(CalcError::UnexpectedToken { at }),
            _ => {
                let function = Function::from_name(word).ok_or_else(|| CalcError::UnknownName {
                    name: word.chars().take(16).collect(),
                })?;
                self.expect(&Token::Open)?;
                Ok(Expr::Call(function, Box::new(self.group(depth)?)))
            }
        }
    }
}

#[cfg(test)]
mod tests;
