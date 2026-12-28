//! Taking apart the lines of the kernel's audit (`apparmor="DENIED" operation="open" ...`,
//! `type=USER_LOGIN ... res=success`). Pure text, no files.
//!
//! The text is untrusted: a program can influence names and paths in it. Nothing here fails: what
//! does not look like a pair is skipped, an unclosed quote takes the rest of the line.

/// The `key=value` and `key="quoted value"` pairs of a line, in order.
pub fn fields(line: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        rest = &rest[start..];
        let token_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let Some(equals) = rest[..token_end].find('=') else {
            rest = &rest[token_end..];
            continue;
        };
        let key = &rest[..equals];
        let after = &rest[equals.saturating_add(1)..];
        let (value, used) = match after.strip_prefix('"') {
            Some(quoted) => match quoted.find('"') {
                Some(end) => (&quoted[..end], equals.saturating_add(end).saturating_add(3)),
                None => (quoted, rest.len()),
            },
            None => {
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                (&after[..end], equals.saturating_add(end).saturating_add(1))
            }
        };
        found.push((key, value));
        rest = &rest[used..];
    }
    found
}

/// Text safe to draw: control characters (escape sequences among them) replaced, and cut to `most`
/// characters.
pub fn clean(text: &str, most: usize) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(most)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_come_in_order_with_quoted_values_whole() {
        assert_eq!(
            fields("a=1 b=\"x y\" word c=3"),
            [("a", "1"), ("b", "x y"), ("c", "3")]
        );
    }

    #[test]
    fn odd_lines_do_not_loop_or_panic() {
        assert_eq!(fields("a=\"b"), [("a", "b")]);
        assert_eq!(fields("="), [("", "")]);
        assert!(fields("   ").is_empty() && fields("").is_empty());
    }

    #[test]
    fn control_characters_are_replaced_and_the_text_is_cut() {
        assert_eq!(clean("a\u{1b}[2Jb", 100), "a?[2Jb");
        assert_eq!(clean("abcdef", 3), "abc");
    }
}
