//! Both formats of apt read into their entries, and one entry put in the place of another.

use super::Section;

const MAX_VALUE: usize = 500;
/// The name of the options of a one-line entry, which are shown and never changed.
const OPTIONS: &str = "Options";

/// One line, or one stanza, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Where it is in its file.
    pub start: usize,
    pub text: String,
    pub section: Section,
}

impl Block {
    pub fn enabled(&self) -> bool {
        !value(&self.section, "Enabled").is_some_and(|v| v.eq_ignore_ascii_case("no"))
    }
}

/// The value of a field, whose name apt reads in any case.
pub fn value<'a>(section: &'a Section, key: &str) -> Option<&'a str> {
    section
        .entries
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

/// A `deb` or `deb-src` line in its parts. The comment keeps the blanks before it.
pub(super) struct Line<'a> {
    /// Whether the whole line is commented out, which is how a line is switched off.
    pub(super) off: bool,
    pub(super) kind: &'a str,
    pub(super) options: &'a str,
    pub(super) uri: &'a str,
    pub(super) suite: &'a str,
    pub(super) components: Vec<&'a str>,
    pub(super) comment: &'a str,
}

pub(super) fn parse_line(line: &str) -> Option<Line<'_>> {
    let mut line = line.trim_end_matches(['\n', '\r']).trim_start();
    let off = line.starts_with('#');
    if off {
        line = line.trim_start_matches(['#', ' ', '\t']);
    }
    let cut = line
        .match_indices('#')
        .map(|(at, _)| at)
        .find(|at| line[..*at].ends_with([' ', '\t']))
        .map_or(line.len(), |at| line[..at].trim_end().len());
    let (said, comment) = line.split_at(cut);
    let (kind, mut rest) = said.split_once([' ', '\t'])?;
    if kind != "deb" && kind != "deb-src" {
        return None;
    }
    rest = rest.trim_start();
    let mut options = "";
    if rest.starts_with('[') {
        let end = rest.find(']')?.saturating_add(1);
        (options, rest) = rest.split_at(end);
    }
    let mut words = rest.split_whitespace();
    let (uri, suite) = (words.next()?, words.next()?);
    // A comment that only talks about "deb lines" has no address.
    if off && !uri.contains(':') {
        return None;
    }
    Some(Line {
        off,
        kind,
        options,
        uri,
        suite,
        components: words.collect(),
        comment,
    })
}

fn lines_of(text: &str) -> Vec<Block> {
    let mut start = 0usize;
    let mut blocks = vec![];
    for line in text.split_inclusive('\n') {
        if let Some(parsed) = parse_line(line) {
            let mut entries = vec![("Types".to_owned(), parsed.kind.to_owned())];
            if !parsed.options.is_empty() {
                entries.push((OPTIONS.to_owned(), parsed.options.to_owned()));
            }
            entries.push(("URIs".to_owned(), parsed.uri.to_owned()));
            entries.push(("Suites".to_owned(), parsed.suite.to_owned()));
            entries.push(("Components".to_owned(), parsed.components.join(" ")));
            if parsed.off {
                entries.push(("Enabled".to_owned(), "no".to_owned()));
            }
            blocks.push(Block {
                start,
                text: line.to_owned(),
                section: Section {
                    entries,
                    commented_baseurl: None,
                },
            });
        }
        start = start.saturating_add(line.len());
    }
    blocks
}

/// The `Name: value` of a line of a stanza.
pub(super) fn field(line: &str) -> Option<(&str, &str)> {
    if line.starts_with([' ', '\t', '#']) {
        return None;
    }
    line.split_once(':').map(|(k, v)| (k.trim_end(), v.trim()))
}

pub(super) fn continues(line: &str) -> bool {
    line.starts_with([' ', '\t']) && !line.trim().is_empty()
}

fn stanza(start: usize, text: &str) -> Option<Block> {
    let mut entries: Vec<(String, String)> = vec![];
    for line in text.lines() {
        if let Some((key, value)) = field(line) {
            entries.push((key.to_owned(), value.to_owned()));
        } else if continues(line)
            && let Some((_, value)) = entries.last_mut()
            // A key written inside the file can be long: only its start is shown.
            && value.len() < MAX_VALUE
        {
            if !value.is_empty() {
                value.push(' ');
            }
            value.push_str(line.trim());
        }
    }
    (!entries.is_empty()).then(|| Block {
        start,
        text: text.to_owned(),
        section: Section {
            entries,
            commented_baseurl: None,
        },
    })
}

fn stanzas_of(text: &str) -> Vec<Block> {
    let mut blocks = vec![];
    let (mut at, mut start) = (0usize, 0usize);
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() {
            blocks.extend(stanza(start, &text[start..at]));
            start = at.saturating_add(line.len());
        }
        at = at.saturating_add(line.len());
    }
    blocks.extend(stanza(start, &text[start..]));
    blocks
}

/// The repositories of a file, in the format its name says.
pub fn blocks(text: &str, deb822: bool) -> Vec<Block> {
    if deb822 {
        stanzas_of(text)
    } else {
        lines_of(text)
    }
}

/// `text` with the entry `was` replaced by `new`, or taken away. `None` when it is not there as
/// it was said.
pub fn replace(text: &str, deb822: bool, was: &str, new: Option<&str>) -> Option<String> {
    let block = blocks(text, deb822).into_iter().find(|b| b.text == was)?;
    let head = &text[..block.start];
    let mut tail = &text[block.start.saturating_add(block.text.len())..];
    if new.is_none() && deb822 {
        // The blank line that parted it from the next one goes with it.
        tail = tail.strip_prefix('\n').unwrap_or(tail);
    }
    Some(format!("{head}{}{tail}", new.unwrap_or_default()))
}
