//! `sysdeck --check-config FILE`: what the real reader would make of a file, told value by value.
//!
//! It is the reader itself (the same bounded read, the same parser, the same `Deserialize` of
//! `Config` and the same checks of every value, in `file` and `Config::sanitized`), run on one file
//! and compared with its own result, so no rule is written twice. A file is good only if the
//! program would keep every value it says and has a use for every key.

use std::path::Path;

use toml::{Table, Value};

use super::{Config, file, merge::is_empty};

/// What is wrong with the file at `path`, one line for each problem. Nothing wrong is an empty list.
pub fn check_file(path: &Path) -> Vec<String> {
    let seen = file::bytes(path);
    let table = match &seen {
        Ok(Some(_)) => match file::parse_table(&seen) {
            Ok(table) => table,
            Err(problem) => return vec![format!("it cannot be used: {problem}")],
        },
        Ok(None) => return vec!["there is no such file".to_owned()],
        Err(problem) => return vec![format!("it cannot be read: {problem}")],
    };
    let mut ignored = Vec::new();
    let read: Result<Config, _> =
        serde_ignored::deserialize(table, |key| ignored.push(key.to_string()));
    let Ok(read) = read else {
        return vec!["it is not a configuration".to_owned()];
    };
    let (Ok(read_table), Ok(kept)) = (
        Table::try_from(&read),
        Table::try_from(read.clone().sanitized()),
    ) else {
        return vec!["it cannot be written back".to_owned()];
    };
    let mut problems: Vec<String> = ignored
        .into_iter()
        .map(|key| format!("`{key}` is not a key sysdeck knows: it is ignored"))
        .collect();
    dropped(&read_table, &kept, "", &mut problems);
    problems
}

/// Values that the checks of the program would drop or change: what is in `read` and not in `kept`.
pub(super) fn dropped(read: &Table, kept: &Table, at: &str, problems: &mut Vec<String>) {
    for (key, value) in read {
        let name = join(at, key);
        match (value, kept.get(key)) {
            (Value::Table(inner), Some(Value::Table(kept))) => {
                dropped(inner, kept, &name, problems)
            }
            (Value::Table(inner), None) => dropped(inner, &Table::new(), &name, problems),
            (Value::Array(items), Some(Value::Array(left))) => {
                lost_items(&name, items, left, problems);
            }
            (_, Some(left)) if left == value => {}
            (_, Some(left)) => {
                problems.push(format!("`{name}` is {value}, which would become {left}"))
            }
            (_, None) if is_empty(value) => {}
            (_, None) => problems.push(format!("`{name}` is out of bounds and would be dropped")),
        }
    }
}

fn lost_items(name: &str, read: &[Value], kept: &[Value], problems: &mut Vec<String>) {
    if kept.len() < read.len() {
        let lost = read.len().saturating_sub(kept.len());
        problems.push(format!(
            "`{name}`: {lost} of {} entries would be dropped",
            read.len()
        ));
    } else if !same_items(read, kept) {
        problems.push(format!("`{name}`: an entry would be changed"));
    }
}

/// The same entries, in whatever order: the program sorts some lists.
fn same_items(read: &[Value], kept: &[Value]) -> bool {
    let mut left: Vec<String> = read.iter().map(Value::to_string).collect();
    let mut right: Vec<String> = kept.iter().map(Value::to_string).collect();
    left.sort();
    right.sort();
    left == right
}

fn join(at: &str, key: &str) -> String {
    if at.is_empty() {
        key.to_owned()
    } else {
        format!("{at}.{key}")
    }
}
