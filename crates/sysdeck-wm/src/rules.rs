//! The rules of windows: which are floated, tiled, put to fill the screen, sent to a workspace
//! or let to tear, by the name of the program or the title. The file is the user's own and
//! untrusted: its size, the lines, the words and the patterns are bounded before anything is
//! kept, and a line that is not understood is told with its number and nothing of the file is
//! used (the last good one stays).
//!
//! A line is `app=NAME` and/or `title=TEXT`, then the actions: `float`, `tile`, `fullscreen`,
//! `tearing` and `workspace N`. A name or text may be in double quotes and may have `*`, which
//! stands for anything (`steam_app_*`). Case counts. A line starting with `#` is a comment.

use sysdeck_wm_tree::{WORKSPACES, WorkspaceNumber};

/// The longest file read, the most rules in it, the longest line and the longest pattern.
pub const MOST_BYTES: u64 = 64 * 1024;
const MOST_RULES: usize = 256;
const LONGEST_LINE: usize = 512;
const LONGEST_PATTERN: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Float,
    Tile,
    Fullscreen,
    Tearing,
    Workspace(WorkspaceNumber),
}

/// What a line of the file says wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub line: usize,
    pub what: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    app: Option<String>,
    title: Option<String>,
    actions: Vec<Action>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules(Vec<Rule>);

impl Rules {
    /// All the rules of `text`, or everything that is wrong in it.
    pub fn parse(text: &str) -> Result<Self, Vec<Problem>> {
        let mut rules = Vec::new();
        let mut problems = Vec::new();
        for (at, line) in text.lines().enumerate() {
            let number = at.saturating_add(1);
            match rule_of(line) {
                Ok(Some(rule)) if rules.len() < MOST_RULES => rules.push(rule),
                Ok(Some(_)) => problems.push(Problem {
                    line: number,
                    what: format!("more than {MOST_RULES} rules"),
                }),
                Ok(None) => {}
                Err(what) => problems.push(Problem { line: number, what }),
            }
        }
        if problems.is_empty() {
            Ok(Self(rules))
        } else {
            Err(problems)
        }
    }

    /// The actions of every rule that fits, in the order of the file.
    pub fn actions_for(&self, app: &str, title: &str) -> Vec<Action> {
        self.0
            .iter()
            .filter(|rule| fits(rule, app, title))
            .flat_map(|rule| rule.actions.iter().copied())
            .collect()
    }

    /// Whether a rule that fits lets the window tear.
    pub fn tears(&self, app: &str, title: &str) -> bool {
        self.actions_for(app, title).contains(&Action::Tearing)
    }
}

/// Whether a window is the one the rule is about: every matcher it has must fit.
fn fits(rule: &Rule, app: &str, title: &str) -> bool {
    let each = |pattern: &Option<String>, text: &str| {
        pattern.as_deref().is_none_or(|pattern| glob(pattern, text))
    };
    each(&rule.app, app) && each(&rule.title, title)
}

/// `*` is any run of characters, also none. Written as a loop: a pattern cannot make it slow.
fn glob(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0usize, 0usize);
    // Where the last `*` was and how much of the text it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        let got = text.get(t).copied();
        match pattern.get(p).copied() {
            Some('*') => {
                star = Some((p, t));
                p = p.saturating_add(1);
            }
            Some(c) if Some(c) == got => {
                p = p.saturating_add(1);
                t = t.saturating_add(1);
            }
            _ => match star {
                Some((at, from)) => {
                    let next = from.saturating_add(1);
                    star = Some((at, next));
                    p = at.saturating_add(1);
                    t = next;
                }
                None => return false,
            },
        }
    }
    pattern
        .get(p..)
        .is_some_and(|rest| rest.iter().all(|c| *c == '*'))
}

/// The words of a line, with what is between double quotes as part of one word. `None` for a
/// quote that is not closed.
fn words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let (mut word, mut quoted, mut any) = (String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if any {
        words.push(word);
    }
    Some(words)
}

fn rule_of(line: &str) -> Result<Option<Rule>, String> {
    if line.len() > LONGEST_LINE {
        return Err(format!("a line of more than {LONGEST_LINE} bytes"));
    }
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let words = words(line).ok_or("a quote that is not closed")?;
    let mut rule = Rule {
        app: None,
        title: None,
        actions: Vec::new(),
    };
    let mut words = words.into_iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "float" => rule.actions.push(Action::Float),
            "tile" => rule.actions.push(Action::Tile),
            "fullscreen" => rule.actions.push(Action::Fullscreen),
            "tearing" => rule.actions.push(Action::Tearing),
            "workspace" => {
                let number = words.next().ok_or("`workspace` needs a number")?;
                rule.actions.push(Action::Workspace(workspace(&number)?));
            }
            other => match other.split_once('=') {
                Some(("app", value)) => rule.app = Some(pattern(value, "app")?),
                Some(("title", value)) => rule.title = Some(pattern(value, "title")?),
                _ => return Err(format!("`{}` is not understood", shown(other))),
            },
        }
    }
    if rule.app.is_none() && rule.title.is_none() {
        return Err("a rule needs `app=` or `title=`".into());
    }
    if rule.actions.is_empty() {
        return Err("a rule needs an action: float, tile, fullscreen, tearing or workspace".into());
    }
    Ok(Some(rule))
}

fn pattern(value: &str, key: &str) -> Result<String, String> {
    if value.is_empty() || value.chars().count() > LONGEST_PATTERN {
        return Err(format!(
            "`{key}=` needs between 1 and {LONGEST_PATTERN} characters"
        ));
    }
    Ok(value.to_owned())
}

fn workspace(word: &str) -> Result<WorkspaceNumber, String> {
    word.parse::<u8>()
        .ok()
        .and_then(WorkspaceNumber::new)
        .ok_or_else(|| format!("a workspace is a number from 1 to {WORKSPACES}"))
}

/// A word cut and cleaned to be told back.
fn shown(word: &str) -> String {
    word.chars().filter(|c| !c.is_control()).take(40).collect()
}

#[cfg(test)]
mod tests;
