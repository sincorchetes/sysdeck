//! The list of applications to choose from, over the list of types.

use crossterm::event::KeyCode;
use sysdeck_mimeapps::{Catalog, Config};

use crate::work::Op;

/// An application that can be chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    pub op: Op,
    pub mime: String,
    pub choices: Vec<Choice>,
    pub cursor: usize,
}

/// What a key does to the picker.
#[derive(Debug, PartialEq, Eq)]
pub enum Pressed {
    Nothing,
    Close,
    Chosen(Choice),
}

impl Picker {
    /// The choices for `op` on `mime`: to add, every application that says it opens the type;
    /// for the rest, those that open it now.
    pub fn new(op: Op, mime: &str, catalog: &Catalog, config: &Config) -> Self {
        let ids: Vec<String> = if op == Op::Add {
            catalog.apps_for(mime).map(|app| app.id.clone()).collect()
        } else {
            config.resolve(catalog, mime).candidates
        };
        let choices = ids
            .into_iter()
            .map(|id| Choice {
                name: catalog
                    .app(&id)
                    .map_or_else(|| id.clone(), |a| a.name.clone()),
                id,
            })
            .collect();
        Self {
            op,
            mime: mime.to_owned(),
            choices,
            cursor: 0,
        }
    }

    pub fn press(&mut self, code: KeyCode) -> Pressed {
        let last = self.choices.len().saturating_sub(1);
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.cursor = (self.cursor + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Esc => return Pressed::Close,
            KeyCode::Enter => {
                return self
                    .choices
                    .get(self.cursor)
                    .cloned()
                    .map_or(Pressed::Nothing, Pressed::Chosen);
            }
            _ => {}
        }
        Pressed::Nothing
    }
}

#[cfg(test)]
mod tests;
