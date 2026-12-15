//! The words of a line of `wm.conf`: separated by spaces, and a word may be in double quotes
//! (`\"` and `\\` inside them). Nothing is expanded: no `~`, no `$`, no globs, no shell.

/// The most words in a line, and the longest word, in bytes.
pub const MOST_WORDS: usize = 32;
pub const LONGEST_WORD: usize = 256;

fn keep(words: &mut Vec<String>, word: String) -> Result<(), String> {
    if words.len() >= MOST_WORDS {
        return Err(format!("more than {MOST_WORDS} words"));
    }
    if word.len() > LONGEST_WORD {
        return Err(format!("a word of more than {LONGEST_WORD} bytes"));
    }
    words.push(word);
    Ok(())
}

pub fn split(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quoted, mut started) = (false, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\t' | ' ' if !quoted => {
                if started {
                    keep(&mut words, std::mem::take(&mut word))?;
                    started = false;
                }
            }
            c if c.is_control() && c != '\t' => return Err("a control character".to_owned()),
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' if quoted => match chars.next() {
                Some(escaped @ ('"' | '\\')) => word.push(escaped),
                _ => return Err("inside quotes a backslash goes before \" or \\".to_owned()),
            },
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err("a quote that is not closed".to_owned());
    }
    if started {
        keep(&mut words, word)?;
    }
    Ok(words)
}
