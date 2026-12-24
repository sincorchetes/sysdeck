//! The arguments of a program, read against its table. Bounded before anything is looked at, and
//! never a panic: what is wrong is a `Fault`.

use std::{ffi::OsString, slice::Iter};

use crate::spec::{Opt, Rest, Spec};

/// More arguments than this are refused: no program of ours is given hundreds.
pub const MOST_ARGUMENTS: usize = 256;
/// An argument longer than this (bytes) is refused.
pub const LONGEST_ARGUMENT: usize = 4096;

/// What was given.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed<'a> {
    /// The options, in the order they came, by their long name, with their value if they take one.
    pub given: Vec<(&'a str, Option<String>)>,
    /// What was not an option, as it came: a path or a program need not be text.
    pub rest: Vec<OsString>,
}

impl Parsed<'_> {
    pub fn has(&self, long: &str) -> bool {
        self.given.iter().any(|(name, _)| *name == long)
    }

    /// The value of an option, the last one if it was given twice.
    pub fn value(&self, long: &str) -> Option<&str> {
        let (_, value) = self.given.iter().rev().find(|(name, _)| *name == long)?;
        value.as_deref()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<'a> {
    Help,
    Version,
    Run(Parsed<'a>),
}

/// What was wrong. The text is the argument as it came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    Unknown(String),
    MissingValue(String),
    TakesNoValue(String),
    Unexpected(String),
    NotText(String),
    TooMany,
    TooLong,
}

/// `-h`, `--help`, `-V` and `--version` end the reading where they are met: what comes before them
/// has already been checked, what comes after has not.
pub fn parse<'a>(spec: &'a Spec<'a>, args: &[OsString]) -> Result<Outcome<'a>, Fault> {
    if args.len() > MOST_ARGUMENTS {
        return Err(Fault::TooMany);
    }
    if args.iter().any(|arg| arg.len() > LONGEST_ARGUMENT) {
        return Err(Fault::TooLong);
    }
    let mut parsed = Parsed::default();
    let mut left = args.iter();
    let mut options_ended = false;
    while let Some(arg) = left.next() {
        let step = match arg.to_str() {
            Some("--") if !options_ended => {
                options_ended = true;
                Step::Next
            }
            Some(text) if !options_ended && text.starts_with("--") => {
                long(spec, text, &mut left, &mut parsed)?
            }
            Some(text) if !options_ended && text.starts_with('-') && text != "-" => {
                short(spec, text, &mut left, &mut parsed)?
            }
            _ => positional(spec, arg, &mut left, &mut parsed)?,
        };
        match step {
            Step::Next => {}
            Step::Done => break,
            Step::Help => return Ok(Outcome::Help),
            Step::Version => return Ok(Outcome::Version),
        }
    }
    Ok(Outcome::Run(parsed))
}

enum Step {
    Next,
    Done,
    Help,
    Version,
}

fn positional(
    spec: &Spec<'_>,
    arg: &OsString,
    left: &mut Iter<'_, OsString>,
    parsed: &mut Parsed<'_>,
) -> Result<Step, Fault> {
    match spec.rest {
        Rest::Refuse => Err(Fault::Unexpected(arg.to_string_lossy().into_owned())),
        Rest::Collect => {
            parsed.rest.push(arg.clone());
            Ok(Step::Next)
        }
        Rest::Verbatim => {
            parsed.rest.push(arg.clone());
            parsed.rest.extend(left.cloned());
            Ok(Step::Done)
        }
    }
}

fn long<'a>(
    spec: &'a Spec<'a>,
    text: &str,
    left: &mut Iter<'_, OsString>,
    parsed: &mut Parsed<'a>,
) -> Result<Step, Fault> {
    let body = text.strip_prefix("--").unwrap_or(text);
    let (name, inline) = match body.split_once('=') {
        Some((name, value)) => (name, Some(value.to_owned())),
        None => (body, None),
    };
    let built_in = match name {
        "help" => Some(Step::Help),
        "version" => Some(Step::Version),
        _ => None,
    };
    if let Some(step) = built_in {
        return if inline.is_some() {
            Err(Fault::TakesNoValue(text.to_owned()))
        } else {
            Ok(step)
        };
    }
    let option = spec
        .options
        .iter()
        .find(|option| option.long == name)
        .ok_or_else(|| Fault::Unknown(text.to_owned()))?;
    take(option, inline, text, left, parsed)?;
    Ok(Step::Next)
}

fn short<'a>(
    spec: &'a Spec<'a>,
    text: &str,
    left: &mut Iter<'_, OsString>,
    parsed: &mut Parsed<'a>,
) -> Result<Step, Fault> {
    let mut cluster = text.strip_prefix('-').unwrap_or(text);
    while let Some(letter) = cluster.chars().next() {
        cluster = cluster.get(letter.len_utf8()..).unwrap_or_default();
        match letter {
            'h' => return Ok(Step::Help),
            'V' => return Ok(Step::Version),
            _ => {}
        }
        let option = spec
            .options
            .iter()
            .find(|option| option.short == Some(letter))
            .ok_or_else(|| Fault::Unknown(format!("-{letter}")))?;
        if option.value.is_none() {
            take(option, None, text, left, parsed)?;
            continue;
        }
        // The rest of the cluster is the value (`-ofile`, `-o=file`); with none, the next argument.
        let tail = cluster.strip_prefix('=').unwrap_or(cluster);
        let inline = (!cluster.is_empty()).then(|| tail.to_owned());
        take(option, inline, text, left, parsed)?;
        break;
    }
    Ok(Step::Next)
}

/// Records an option with its value: the one that came with it, or the next argument.
fn take<'a>(
    option: &'a Opt<'a>,
    inline: Option<String>,
    shown: &str,
    left: &mut Iter<'_, OsString>,
    parsed: &mut Parsed<'a>,
) -> Result<(), Fault> {
    let value = match (option.value, inline) {
        (None, None) => None,
        (None, Some(_)) => return Err(Fault::TakesNoValue(shown.to_owned())),
        (Some(_), Some(value)) => Some(value),
        (Some(_), None) => {
            let next = left
                .next()
                .ok_or_else(|| Fault::MissingValue(shown.to_owned()))?;
            let text = next
                .to_str()
                .ok_or_else(|| Fault::NotText(next.to_string_lossy().into_owned()))?;
            Some(text.to_owned())
        }
    };
    parsed.given.push((option.long, value));
    Ok(())
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rest;
