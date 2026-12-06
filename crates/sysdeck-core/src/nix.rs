//! Writing settings as the lines of a NixOS configuration, for the user to read and copy.
//! sysdeck never writes a configuration file: this only builds text. Every value that comes
//! from the machine is untrusted, so strings are escaped as Nix reads them.

/// A value of the Nix language, of the few kinds the panels need.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Bool(bool),
    Int(i64),
    List(Vec<Value>),
}

impl Value {
    fn render(&self) -> String {
        match self {
            Value::Text(text) => string(text),
            Value::Bool(on) => on.to_string(),
            Value::Int(number) => number.to_string(),
            Value::List(items) => {
                let items: Vec<String> = items.iter().map(Value::render).collect();
                format!("[ {} ]", items.join(" "))
            }
        }
    }
}

/// `text` as a Nix string: quotes, backslashes and `${` (which would start an expression) are
/// escaped, line breaks and tabs are written as escapes, and any other control character is
/// replaced, because Nix strings have no way to write it.
pub fn string(text: &str) -> String {
    let mut out = String::from('"');
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push('?'),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Whether `name` can stand as a part of an option path without quoting: what the options of
/// NixOS are called.
fn is_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '\''))
}

/// The lines of a configuration: `path = value;`, one for each setting, in the order given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    lines: Vec<String>,
}

impl Config {
    /// A note above what follows, as a comment. Line breaks in it are dropped.
    pub fn comment(&mut self, text: &str) -> &mut Self {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        self.lines.push(format!("# {text}"));
        self
    }

    /// `path = value;`. A path with a part that is not a plain name is left out and `false` is
    /// the answer: the paths are the panel's own constants, never taken from the machine, so
    /// this is a check that a mistake in one cannot write something else.
    pub fn set(&mut self, path: &str, value: Value) -> bool {
        if path.is_empty() || !path.split('.').all(is_name) {
            return false;
        }
        self.lines.push(format!("{path} = {};", value.render()));
        true
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|line| line.starts_with('#'))
    }

    /// The text, one setting a line, ending in a line break.
    pub fn render(&self) -> String {
        let mut text = self.lines.join("\n");
        text.push('\n');
        text
    }
}

#[cfg(test)]
mod tests;
