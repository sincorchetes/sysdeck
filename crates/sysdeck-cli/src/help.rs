//! What a program prints: its help, and why it refused its arguments.

use crate::{parse::Fault, spec::Spec};

/// The most characters of a refused argument that are echoed back.
const SHOWN: usize = 64;

pub fn help(spec: &Spec<'_>) -> String {
    let words = &spec.words;
    let mut text = spec.version.render(spec.name);
    text.push_str(&format!(
        "{}\n\n{}: {} {}\n\n{}:\n",
        spec.about, words.usage, spec.name, spec.usage, words.options
    ));
    let mut rows: Vec<(String, &str)> = spec
        .options
        .iter()
        .map(|option| (left(option), option.help))
        .collect();
    rows.push(("-h, --help".to_owned(), words.help));
    rows.push(("-V, --version".to_owned(), words.version));
    let width = rows
        .iter()
        .map(|(left, _)| left.chars().count())
        .max()
        .unwrap_or(0);
    for (left, help) in rows {
        text.push_str(&format!("  {left:<width$}  {help}\n"));
    }
    text
}

fn left(option: &crate::spec::Opt<'_>) -> String {
    let short = option
        .short
        .map_or_else(|| "    ".to_owned(), |letter| format!("-{letter}, "));
    let value = option
        .value
        .map_or_else(String::new, |name| format!(" {name}"));
    format!("{short}--{}{value}", option.long)
}

/// The message for a refused argument, ready for stderr: what is wrong, and where to look.
pub fn fault(spec: &Spec<'_>, fault: &Fault) -> String {
    let words = &spec.words;
    let (reason, argument) = match fault {
        Fault::Unknown(arg) => (words.unknown_option, Some(arg)),
        Fault::MissingValue(arg) => (words.missing_value, Some(arg)),
        Fault::TakesNoValue(arg) => (words.takes_no_value, Some(arg)),
        Fault::Unexpected(arg) => (words.unexpected, Some(arg)),
        Fault::NotText(arg) => (words.not_text, Some(arg)),
        Fault::TooMany => (words.too_many, None),
        Fault::TooLong => (words.too_long, None),
    };
    let what = argument.map_or_else(String::new, |arg| format!(": {}", shown(arg)));
    format!(
        "{}: {reason}{what}\n{} '{} --help'.\n",
        spec.name, words.try_help, spec.name
    )
}

/// An argument is typed by anyone: what would move the cursor or change the title of the terminal
/// is not echoed, and a long one is cut.
fn shown(argument: &str) -> String {
    let mut text: String = argument
        .chars()
        .take(SHOWN)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    if argument.chars().count() > SHOWN {
        text.push_str("...");
    }
    text
}

#[cfg(test)]
mod tests;
