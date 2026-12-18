//! How the system-wide default and the user's file make one configuration, and what a change
//! writes back. The rule is by top-level key: if the user's file has the key, its whole value is
//! the user's (a table or a list is never mixed with the one under it); if not, the default's.

use toml::{Table, Value};

use super::{Config, file};

/// One file of the two, read: its table, or why it could not be used (the table is empty then).
pub(super) struct Layer {
    pub(super) table: Table,
    pub(super) problem: Option<String>,
}

impl Layer {
    pub(super) fn of(seen: &file::Seen) -> Self {
        match file::parse_table(seen) {
            Ok(table) => Self {
                table,
                problem: None,
            },
            Err(problem) => Self {
                table: Table::new(),
                problem: Some(problem),
            },
        }
    }

    pub(super) fn none() -> Self {
        Self {
            table: Table::new(),
            problem: None,
        }
    }
}

/// What both files say together, every value checked.
pub(super) fn view(base: &Layer, user: &Layer) -> Config {
    let mut table = base.table.clone();
    for (key, value) in &user.table {
        table.insert(key.clone(), value.clone());
    }
    table
        .try_into::<Config>()
        .map(Config::sanitized)
        .unwrap_or_default()
}

/// The text of the user's file once `before` (the merged view) became `after`: the user's own
/// keys stay, a key that `after` changed is written with its new value, and nothing else of the
/// default is copied. A list or table that was emptied is kept as an empty one when the default
/// has the key, or the default would show again.
pub(super) fn user_text(
    base: &Table,
    user: &Table,
    before: &Config,
    after: &Config,
) -> Result<String, String> {
    let wanted = with_changes(user, &table_of(before)?, &table_of(after)?);
    let config = wanted
        .clone()
        .try_into::<Config>()
        .map_err(|e| e.message().to_owned())?
        .sanitized();
    let checked = table_of(&config)?;
    let mut text = Table::new();
    for (key, value) in wanted {
        if let Some(sanitized) = checked.get(&key) {
            text.insert(key, sanitized.clone());
        } else if base.contains_key(&key) && is_empty(&value) {
            text.insert(key, value);
        }
    }
    toml::to_string(&text).map_err(|e| e.to_string())
}

fn with_changes(user: &Table, before: &Table, after: &Table) -> Table {
    let mut wanted = user.clone();
    for key in before.keys().chain(after.keys()) {
        if before.get(key) == after.get(key) {
            continue;
        }
        match (after.get(key), before.get(key)) {
            (Some(value), _) => wanted.insert(key.clone(), value.clone()),
            (None, Some(Value::Array(_))) => wanted.insert(key.clone(), Value::Array(Vec::new())),
            (None, Some(Value::Table(_))) => wanted.insert(key.clone(), Value::Table(Table::new())),
            (None, _) => wanted.remove(key),
        };
    }
    wanted
}

fn table_of(config: &Config) -> Result<Table, String> {
    Table::try_from(config).map_err(|e| e.to_string())
}

pub(super) fn is_empty(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.is_empty(),
        Value::Table(table) => table.is_empty(),
        _ => false,
    }
}
