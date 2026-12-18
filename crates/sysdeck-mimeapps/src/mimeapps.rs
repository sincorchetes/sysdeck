use crate::error::Error;
use crate::keyfile::{Line, classify, items};
use crate::limits::{MAX_ENTRIES, MAX_FILE, MAX_IDS, MAX_LINE, MAX_LINES};

/// A group of `mimeapps.list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    /// `[Default Applications]`: the applications the user prefers, first one wins.
    Default,
    /// `[Added Associations]`: applications that also open the type.
    Added,
    /// `[Removed Associations]`: applications that must not open the type.
    Removed,
}

impl Section {
    fn group(self) -> &'static str {
        match self {
            Self::Default => "Default Applications",
            Self::Added => "Added Associations",
            Self::Removed => "Removed Associations",
        }
    }
}

/// A `mimeapps.list`, kept as lines so that what is not understood (other groups, other keys,
/// comments, blank lines) is written back as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MimeApps {
    lines: Vec<String>,
}

/// Where a key is in the lines, and where a new one of its group would go.
struct Spot {
    key_lines: Vec<usize>,
    group_end: Option<usize>,
}

impl MimeApps {
    /// Parses a file. Over 1 MiB, a line over 64 KiB, over 50 000 lines or 10 000 entries, or a
    /// NUL byte is an error, never a panic.
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_FILE {
            return Err(Error::TooBig);
        }
        if text.contains('\0') {
            return Err(Error::Malformed);
        }
        let mut lines: Vec<String> = Vec::new();
        for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
            if line.len() > MAX_LINE {
                return Err(Error::TooBig);
            }
            if lines.len() == MAX_LINES {
                return Err(Error::TooMany);
            }
            lines.push(line.to_owned());
        }
        if text.is_empty() {
            lines.clear();
        }
        let parsed = Self { lines };
        if parsed.entries() > MAX_ENTRIES {
            return Err(Error::TooMany);
        }
        Ok(parsed)
    }

    /// The file as it is written: every line, and one newline at the end.
    pub fn to_text(&self) -> String {
        let mut text = self.lines.join("\n");
        if !self.lines.is_empty() {
            text.push('\n');
        }
        text
    }

    /// The desktop file ids of `mime` in `section`, in order (the first line of the key wins).
    pub fn list(&self, section: Section, mime: &str) -> Vec<String> {
        let spot = self.locate(section, mime);
        let Some(&first) = spot.key_lines.first() else {
            return Vec::new();
        };
        match classify(&self.lines[first]) {
            Line::Pair(_, value) => items(value).take(MAX_IDS).map(str::to_owned).collect(),
            _ => Vec::new(),
        }
    }

    /// Makes `ids` the whole list of `mime` in `section`; an empty list removes the key. The
    /// first line of the key is rewritten, repeated ones are dropped, a new key goes to the end
    /// of its group, and the group is made if there is none. Names are not checked here (see
    /// [`set_default`](crate::set_default) and the others, which do).
    pub fn set_list(&mut self, section: Section, mime: &str, ids: &[String]) -> Result<(), Error> {
        if ids.len() > MAX_IDS {
            return Err(Error::TooMany);
        }
        let spot = self.locate(section, mime);
        if ids.is_empty() {
            for &at in spot.key_lines.iter().rev() {
                self.lines.remove(at);
            }
            return Ok(());
        }
        let line = format!("{mime}={};", ids.join(";"));
        if line.len() > MAX_LINE {
            return Err(Error::TooBig);
        }
        if let Some((&first, rest)) = spot.key_lines.split_first() {
            self.lines[first] = line;
            for &at in rest.iter().rev() {
                self.lines.remove(at);
            }
            return Ok(());
        }
        if self.entries() >= MAX_ENTRIES || self.lines.len() + 3 > MAX_LINES {
            return Err(Error::TooMany);
        }
        match spot.group_end {
            Some(end) => self.lines.insert(end, line),
            None => {
                if self
                    .lines
                    .last()
                    .is_some_and(|last| !last.trim().is_empty())
                {
                    self.lines.push(String::new());
                }
                self.lines.push(format!("[{}]", section.group()));
                self.lines.push(line);
            }
        }
        Ok(())
    }

    fn entries(&self) -> usize {
        let mut in_group = false;
        self.lines
            .iter()
            .filter(|line| match classify(line) {
                Line::Group(_) => {
                    in_group = true;
                    false
                }
                Line::Pair(..) => in_group,
                _ => false,
            })
            .count()
    }

    fn locate(&self, section: Section, mime: &str) -> Spot {
        let mut spot = Spot {
            key_lines: Vec::new(),
            group_end: None,
        };
        let mut inside = false;
        for (at, line) in self.lines.iter().enumerate() {
            match classify(line) {
                Line::Group(name) => {
                    inside = name == section.group();
                    if inside {
                        spot.group_end = Some(at + 1);
                    }
                }
                Line::Blank | Line::Comment => {}
                Line::Pair(key, _) if inside => {
                    spot.group_end = Some(at + 1);
                    if key == mime {
                        spot.key_lines.push(at);
                    }
                }
                _ if inside => spot.group_end = Some(at + 1),
                _ => {}
            }
        }
        spot
    }
}

#[cfg(test)]
mod tests;
