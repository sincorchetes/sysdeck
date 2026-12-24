//! The command line of every program of sysdeck (`docs/design/cli.md`): one table of options per
//! program, read by the parser, by `-h` and by the errors, so the help cannot say what the program
//! does not do. It has no dependencies: the services with privileges use it too.

pub mod commit;
mod help;
pub mod lock;
mod minimal;
mod owned;
mod parse;
mod plain;
mod run;
#[cfg(test)]
mod sample;
mod spec;
mod version;

pub use help::{fault, help};
pub use minimal::{minimal, minimal_in};
pub use owned::{KEYS as WORD_KEYS, OwnedWords};
pub use parse::{Fault, LONGEST_ARGUMENT, MOST_ARGUMENTS, Outcome, Parsed, parse};
pub use plain::{plain, plain_in, plain_or_exit};
pub use run::{OK, USAGE, from_env, handle};
pub use spec::{Opt, Rest, Spec, Words};
pub use version::{COMMIT, NUMBER, UNKNOWN, Version, asked};
