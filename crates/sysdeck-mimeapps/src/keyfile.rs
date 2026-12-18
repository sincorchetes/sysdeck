//! The little of the key file syntax (`[Group]`, `key=value`, `# comment`) that these files use.

/// One line, told by what it is.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line<'a> {
    Blank,
    Comment,
    Group(&'a str),
    Pair(&'a str, &'a str),
    /// Anything else: kept when a file is written, never understood.
    Other,
}

pub(crate) fn classify(line: &str) -> Line<'_> {
    let line = line.trim();
    if line.is_empty() {
        Line::Blank
    } else if line.starts_with('#') {
        Line::Comment
    } else if let Some(name) = line
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Line::Group(name)
    } else if let Some((key, value)) = line.split_once('=') {
        match key.trim() {
            "" => Line::Other,
            key => Line::Pair(key, value.trim()),
        }
    } else {
        Line::Other
    }
}

/// The items of a `;`-separated value, with the empty ones left out.
pub(crate) fn items(value: &str) -> impl Iterator<Item = &str> {
    value
        .split(';')
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

/// The `key=value` lines of the first group called `group`.
pub(crate) fn pairs<'a>(text: &'a str, group: &str) -> Vec<(&'a str, &'a str)> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines() {
        match classify(line) {
            Line::Group(name) => {
                if inside {
                    break;
                }
                inside = name == group;
            }
            Line::Pair(key, value) if inside => found.push((key, value)),
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_lines() {
        assert_eq!(classify("   "), Line::Blank);
        assert_eq!(classify(""), Line::Blank);
        assert_eq!(classify(" # c=d"), Line::Comment);
        assert_eq!(classify(" [A b] "), Line::Group("A b"));
        assert_eq!(classify("[]"), Line::Group(""));
        assert_eq!(classify("[open"), Line::Other);
        assert_eq!(classify(" k = v = w "), Line::Pair("k", "v = w"));
        assert_eq!(classify("k="), Line::Pair("k", ""));
        assert_eq!(classify("=v"), Line::Other);
        assert_eq!(classify("text"), Line::Other);
    }

    #[test]
    fn items_skip_empty() {
        assert_eq!(items(" a;;b ; ;").collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(items("").count(), 0);
    }

    #[test]
    fn pairs_of_the_first_group_only() {
        let text = "k=0\n[A]\na=1\n# c\nb=2\n[B]\nc=3\n[A]\nd=4\n";
        assert_eq!(pairs(text, "A"), [("a", "1"), ("b", "2")]);
        assert_eq!(pairs(text, "B"), [("c", "3")]);
        assert!(pairs(text, "C").is_empty());
        assert!(pairs("[A]\na=1\n[B]\n", "B").is_empty());
    }
}
