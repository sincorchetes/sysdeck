//! The line protocol of `polkit-agent-helper-1`: what the helper writes, one line at
//! a time. Pure functions.

/// What the helper says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// PAM wants an answer; `echo` says whether it may be shown while it is typed.
    Prompt {
        text: String,
        echo: bool,
    },
    Info(String),
    Error(String),
    /// The helper is finished: whether the user authenticated.
    Done(bool),
}

/// Reads one line from the helper. Like polkit's own agent library, any line that is
/// not one of the known ones counts as a failure.
pub fn parse(line: &str) -> Event {
    let line = line.trim_end_matches(['\r', '\n']);
    let text = |prefix: &str| line.strip_prefix(prefix).map(unescape);
    if let Some(text) = text("PAM_PROMPT_ECHO_OFF ") {
        Event::Prompt { text, echo: false }
    } else if let Some(text) = text("PAM_PROMPT_ECHO_ON ") {
        Event::Prompt { text, echo: true }
    } else if let Some(text) = text("PAM_ERROR_MSG ") {
        Event::Error(text)
    } else if let Some(text) = text("PAM_TEXT_INFO ") {
        Event::Info(text)
    } else {
        Event::Done(line.starts_with("SUCCESS"))
    }
}

/// Undoes the C escapes (`g_strescape`) the helper applies to the text of a message:
/// `\n`, `\t`..., `\\`, `\"` and octal `\NNN` for the bytes that are not printable
/// ASCII, which is how every non-ASCII letter arrives.
fn unescape(text: &str) -> String {
    let mut bytes = text.bytes().peekable();
    let mut out = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        match bytes.next() {
            None => out.push(b'\\'),
            Some(digit @ b'0'..=b'7') => {
                let mut value = u32::from(digit - b'0');
                for _ in 0..2 {
                    let Some(next) = bytes.next_if(|b| matches!(b, b'0'..=b'7')) else {
                        break;
                    };
                    value = value * 8 + u32::from(next - b'0');
                }
                out.push(value as u8);
            }
            Some(other) => out.push(single_escape(other)),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a backslash and one letter stand for; any other character stands for itself.
fn single_escape(escape: u8) -> u8 {
    match escape {
        b'b' => 0x08,
        b'f' => 0x0C,
        b'n' => b'\n',
        b'r' => b'\r',
        b't' => b'\t',
        b'v' => 0x0B,
        literal => literal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_prompt_asks_for_a_secret() {
        assert_eq!(
            parse("PAM_PROMPT_ECHO_OFF Password: \n"),
            Event::Prompt {
                text: "Password: ".into(),
                echo: false
            }
        );
    }

    #[test]
    fn a_visible_prompt_may_be_echoed() {
        assert_eq!(
            parse("PAM_PROMPT_ECHO_ON login: "),
            Event::Prompt {
                text: "login: ".into(),
                echo: true
            }
        );
    }

    #[test]
    fn messages_are_info_or_error() {
        assert_eq!(
            parse("PAM_TEXT_INFO touch the key\n"),
            Event::Info("touch the key".into())
        );
        assert_eq!(
            parse("PAM_ERROR_MSG locked\n"),
            Event::Error("locked".into())
        );
    }

    #[test]
    fn success_and_failure_end_the_conversation() {
        assert_eq!(parse("SUCCESS\n"), Event::Done(true));
        assert_eq!(parse("FAILURE\n"), Event::Done(false));
    }

    #[test]
    fn a_line_nobody_knows_is_a_failure() {
        assert_eq!(parse("whatever\n"), Event::Done(false));
        assert_eq!(parse(""), Event::Done(false));
        assert_eq!(parse("PAM_PROMPT_ECHO_OFFPassword"), Event::Done(false));
    }

    #[test]
    fn an_empty_prompt_is_still_a_prompt() {
        assert_eq!(
            parse("PAM_PROMPT_ECHO_OFF \n"),
            Event::Prompt {
                text: String::new(),
                echo: false
            }
        );
    }

    #[test]
    fn octal_escapes_rebuild_utf8_letters() {
        assert_eq!(unescape(r"Contrase\303\261a: "), "Contraseña: ");
    }

    #[test]
    fn the_c_escapes_are_undone() {
        assert_eq!(unescape(r#"a\tb\nc\\d\"e"#), "a\tb\nc\\d\"e");
        assert_eq!(unescape(r"\b\f\r\v"), "\u{8}\u{c}\r\u{b}");
    }

    #[test]
    fn an_octal_escape_takes_at_most_three_digits() {
        assert_eq!(unescape(r"\1017"), "A7");
        assert_eq!(unescape(r"\0"), "\0");
    }

    #[test]
    fn plain_text_and_a_trailing_backslash_are_left_alone() {
        assert_eq!(unescape("plain"), "plain");
        assert_eq!(unescape("odd\\"), "odd\\");
    }

    #[test]
    fn an_unknown_escape_keeps_the_character() {
        assert_eq!(unescape(r"\q"), "q");
    }

    #[test]
    fn invalid_utf8_is_replaced_not_dropped() {
        assert_eq!(unescape(r"\303"), "\u{FFFD}");
    }
}
