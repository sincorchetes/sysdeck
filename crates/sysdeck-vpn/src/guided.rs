//! The form where a VPN of a plugin we know is filled in: one labelled row for each of its
//! options (see `schema`), the way the network settings of a desktop show them.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_core::vpn_options::{self, MAX_VALUE, Options};
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{
    options::Outcome,
    schema::{self, Answer, Field, Kind},
};

fn is_text(c: char) -> bool {
    !c.is_control()
}

pub struct Guided {
    form: OptionForm,
    fields: &'static [Field],
    /// What the profile had, to keep what the rows do not show.
    original: Options,
    /// For each row, the values a choice offers in the order it shows them.
    values: Vec<Vec<String>>,
}

impl Guided {
    /// The form of the VPN `name`, if the plugin has rows.
    pub fn new(name: &str, plugin: &str, original: &[(String, String)]) -> Option<Self> {
        let fields = schema::fields(plugin)?;
        let mut values = Vec::with_capacity(fields.len());
        let rows = fields
            .iter()
            .map(|field| {
                let offered = schema::choices(field, original);
                values.push(offered.iter().map(|(value, _)| value.clone()).collect());
                row(field, original, offered)
            })
            .collect();
        Some(Self {
            form: OptionForm::new(t!("options_title", name = name), rows),
            fields,
            original: original.to_vec(),
            values,
        })
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        self.form.draw(frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        match self.form.handle_key(code) {
            OptionOutcome::Cancelled => Outcome::Cancelled,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Open | OptionOutcome::Apply => Outcome::Open,
        }
    }

    fn review(&mut self) -> Outcome {
        let answers: Vec<Answer> = (0..self.fields.len()).map(|at| self.answer(at)).collect();
        let missing = self
            .fields
            .iter()
            .zip(&answers)
            .position(|(field, answer)| field.required && *answer == Answer::Text(String::new()));
        if let Some(at) = missing {
            self.form.refuse(at, t!("field_required"));
            return Outcome::Open;
        }
        let merged = schema::merge(self.fields, &self.original, &answers);
        if vpn_options::validate(&merged).is_err() {
            self.form.refuse(0, t!("options_bad_value"));
            return Outcome::Open;
        }
        Outcome::Apply(merged)
    }

    fn answer(&self, at: usize) -> Answer {
        match self.fields[at].kind {
            Kind::Text => Answer::Text(self.form.typed(at).trim().to_owned()),
            Kind::Choice(_) => Answer::Choice(self.values[at][self.form.chosen(at)].clone()),
            Kind::Toggle => Answer::Toggle(self.form.toggled(at)),
        }
    }
}

fn row(field: &Field, original: &[(String, String)], offered: Vec<(String, String)>) -> OptionRow {
    let star = if field.required { " *" } else { "" };
    let label = format!("{}{star}", t!(field.label));
    let current = original
        .iter()
        .find(|(key, _)| key == field.key)
        .map(|(_, value)| value.as_str());
    match field.kind {
        Kind::Text => OptionRow::text(
            label,
            current.unwrap_or_default(),
            is_text,
            MAX_VALUE,
            t!("field_unset"),
        ),
        Kind::Choice(_) => {
            let at = schema::chosen(field, original, &offered);
            OptionRow::choice(
                label,
                offered.into_iter().map(|(_, text)| text).collect(),
                at,
            )
        }
        Kind::Toggle => OptionRow::toggle(label, current == Some(schema::YES)),
    }
}

#[cfg(test)]
mod tests;
