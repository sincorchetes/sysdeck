//! The table of a program: what it accepts, and the words around it. The parser, `-h` and the
//! errors all read this, so what the help says is what the program takes.

use crate::version::Version;

/// One option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opt<'a> {
    /// Without the dashes: `panel` is `--panel`.
    pub long: &'a str,
    pub short: Option<char>,
    /// The name of its value (`FILE`), or `None` for an option that is only there or not.
    pub value: Option<&'a str>,
    pub help: &'a str,
}

/// What the program does with what is not an option.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rest {
    /// Nothing: it is an error.
    Refuse,
    /// Any number, among the options.
    Collect,
    /// A program to run and its arguments: the first one stops the options, and everything after
    /// it is the program's, untouched.
    Verbatim,
}

/// The words the program says in its language. `Words::EN` is the one of the services, which have
/// no catalog; the programs with one give theirs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words<'a> {
    pub usage: &'a str,
    pub options: &'a str,
    pub help: &'a str,
    pub version: &'a str,
    pub unknown_option: &'a str,
    pub missing_value: &'a str,
    pub takes_no_value: &'a str,
    pub unexpected: &'a str,
    pub not_text: &'a str,
    pub too_many: &'a str,
    pub too_long: &'a str,
    /// The start of the last line of an error: `Try` gives `Try 'sysdeck --help'.`
    pub try_help: &'a str,
}

impl Words<'static> {
    pub const EN: Self = Self {
        usage: "Usage",
        options: "Options",
        help: "print this help",
        version: "print the version",
        unknown_option: "unknown option",
        missing_value: "needs a value",
        takes_no_value: "takes no value",
        unexpected: "unexpected argument",
        not_text: "is not text",
        too_many: "too many arguments",
        too_long: "an argument is too long",
        try_help: "Try",
    };
}

/// A program.
#[derive(Debug, Clone, Copy)]
pub struct Spec<'a> {
    pub name: &'a str,
    pub about: &'a str,
    /// What follows the name in the usage line: `[OPTIONS] FILE`.
    pub usage: &'a str,
    pub options: &'a [Opt<'a>],
    pub rest: Rest,
    pub words: Words<'a>,
    pub version: Version<'a>,
}
