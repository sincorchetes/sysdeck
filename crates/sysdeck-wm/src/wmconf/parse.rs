//! The lines of `wm.conf`: a directive each, and everything wrong in the file is told with its
//! line, so that a file with any mistake is not used at all.

use std::collections::{HashMap, HashSet};

use super::combo::Combo;
use super::words::split;
use super::{LONGEST_LINE, MOST_BINDINGS, WmConf, verb};
use crate::rules::Problem;

/// What a line says: nothing (a comment or a blank), a binding, or the turning off of one.
enum Line {
    Nothing,
    Bind(Combo, crate::keys::Action),
    Unbind(Combo),
}

fn directive(line: &str, commands: &mut Vec<Vec<String>>) -> Result<Line, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(Line::Nothing);
    }
    if line.len() > LONGEST_LINE {
        return Err(format!("a line of more than {LONGEST_LINE} bytes"));
    }
    let words = split(line)?;
    let (name, rest) = words.split_first().ok_or("nothing in the line")?;
    match (name.as_str(), rest) {
        ("bind", [combo, action @ ..]) => {
            let action = verb::action(action, commands)?;
            Ok(Line::Bind(Combo::parse(combo)?, action))
        }
        ("bind", []) => Err("bind needs a combo and an action".to_owned()),
        ("unbind", [combo]) => Ok(Line::Unbind(Combo::parse(combo)?)),
        ("unbind", _) => Err("unbind needs one combo".to_owned()),
        (other, _) => Err(format!("{other} is not a directive")),
    }
}

/// Everything in `text`, or everything that is wrong in it.
pub fn parse(text: &str) -> Result<WmConf, Vec<Problem>> {
    let mut binds = HashMap::new();
    let mut unbound = HashSet::new();
    let mut commands = Vec::new();
    let mut problems = Vec::new();
    let mut count = 0;
    for (at, line) in text.lines().enumerate() {
        let number = at.saturating_add(1);
        match directive(line, &mut commands) {
            Ok(Line::Nothing) => {}
            Ok(_) if count >= MOST_BINDINGS => problems.push(Problem {
                line: number,
                what: format!("more than {MOST_BINDINGS} bindings"),
            }),
            Ok(Line::Bind(combo, action)) => {
                count = count.saturating_add(1);
                unbound.remove(&combo);
                binds.insert(combo, action);
            }
            Ok(Line::Unbind(combo)) => {
                count = count.saturating_add(1);
                binds.remove(&combo);
                unbound.insert(combo);
            }
            Err(what) => problems.push(Problem { line: number, what }),
        }
    }
    match problems.is_empty() {
        true => Ok(WmConf {
            binds,
            unbound,
            commands,
        }),
        false => Err(problems),
    }
}
