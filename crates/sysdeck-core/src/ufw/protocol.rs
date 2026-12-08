//! What `sysdeck-ufwd` and the program that runs ufw say to each other over their socket:
//! one line each way, then the rules. The runner trusts nothing of it.

use super::{MAX_RULE, MAX_RULES, NewRule};

/// Longest request taken, and longest reply.
pub const MAX_REQUEST: usize = 1024;
pub const MAX_REPLY: usize = (MAX_RULE + 1) * MAX_RULES + 1024;
const MAX_REASON: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    List,
    Add(NewRule),
    Delete(String),
}

impl Request {
    pub fn encode(&self) -> String {
        match self {
            Request::List => "list\n".to_owned(),
            Request::Add(rule) => format!("add\t{}\n", rule.words().join("\t")),
            Request::Delete(rule) => format!("delete\t{rule}\n"),
        }
    }

    pub fn decode(line: &str) -> Option<Self> {
        let line = line.strip_suffix('\n')?;
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["list"] => Some(Request::List),
            ["add", action, direction, port, protocol, from] => {
                NewRule::parse(action, direction, port, protocol, from)
                    .ok()
                    .map(Request::Add)
            }
            ["delete", rule] if rule.len() <= MAX_RULE && !rule.chars().any(char::is_control) => {
                Some(Request::Delete((*rule).to_owned()))
            }
            _ => None,
        }
    }
}

/// The rules as they are now, or why nothing was done.
pub type Reply = Result<Vec<String>, String>;

pub fn encode_reply(reply: &Reply) -> String {
    match reply {
        Ok(rules) => rules
            .iter()
            .fold("ok\n".to_owned(), |out, rule| out + rule + "\n"),
        Err(reason) => format!("error\t{}\n", one_line(reason)),
    }
}

pub fn decode_reply(text: &str) -> Reply {
    let mut lines = text.lines();
    let head = lines.next().unwrap_or_default();
    if head == "ok" {
        return Ok(lines.take(MAX_RULES).map(str::to_owned).collect());
    }
    Err(match head.strip_prefix("error\t") {
        Some(reason) => one_line(reason),
        None => "the program that runs ufw gave no answer".to_owned(),
    })
}

fn one_line(text: &str) -> String {
    text.trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_REASON)
        .collect()
}
