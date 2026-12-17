//! The boxes where something is typed: a new key, a comment, a passphrase.

use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect};
use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use crate::{
    job::Command,
    model::{MAX_COMMENT, MAX_NAME},
    secret::Passphrase,
    store::{Kind, Spec, is_name},
};

/// The row of a new key that shows how strong its passphrase is.
const STRENGTH_OF_NEW: usize = 5;

/// Most characters a passphrase takes.
const MAX_PASSPHRASE: usize = 256;

const KINDS: [(Kind, &str); 4] = [
    (Kind::Ed25519, "Ed25519"),
    (Kind::Rsa4096, "RSA 4096"),
    (Kind::Rsa3072, "RSA 3072"),
    (Kind::EcdsaP256, "ECDSA P-256"),
];

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')
}

fn is_text(c: char) -> bool {
    !c.is_control()
}

fn secret(label: String) -> OptionRow {
    OptionRow::secret(label, MAX_PASSPHRASE, t!("none"))
}

/// What a key did to a form.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    Cancelled,
    /// The form is done: ask the job for this.
    Send(Command),
}

/// A key of the panel: its name and the fingerprint the user saw when asking.
#[derive(Clone)]
pub struct Target {
    pub name: String,
    pub fingerprint: String,
}

pub enum Form {
    Generate {
        form: OptionForm,
        /// The names already taken.
        taken: Vec<String>,
    },
    Comment {
        target: Target,
        form: OptionForm,
    },
    Passphrase {
        target: Target,
        locked: bool,
        form: OptionForm,
    },
    /// The passphrase of a locked key that is going to the agent.
    Unlock {
        target: Target,
        form: OptionForm,
    },
}

impl Form {
    pub fn generate(taken: Vec<String>, comment: &str) -> Self {
        let kinds = KINDS.iter().map(|(_, label)| (*label).to_owned()).collect();
        let rows = vec![
            OptionRow::text(
                t!("form_name"),
                "id_ed25519",
                is_name_char,
                MAX_NAME,
                t!("none"),
            ),
            OptionRow::choice(t!("form_kind"), kinds, 0),
            OptionRow::text(
                t!("form_comment"),
                comment,
                is_text,
                MAX_COMMENT,
                t!("none"),
            ),
            secret(t!("form_passphrase").into_owned()),
            secret(t!("form_again").into_owned()),
            OptionRow::fixed(t!("form_strength"), ""),
        ];
        Self::Generate {
            form: OptionForm::new(t!("form_new_title"), rows).with_hint(t!("form_new_hint")),
            taken,
        }
    }

    pub fn comment(target: Target, comment: &str) -> Self {
        let row = OptionRow::text(
            t!("form_comment"),
            comment,
            is_text,
            MAX_COMMENT,
            t!("none"),
        );
        let title = t!("form_comment_title", name = &target.name);
        Self::Comment {
            target,
            form: OptionForm::new(title, vec![row]),
        }
    }

    pub fn passphrase(target: Target, locked: bool) -> Self {
        let mut rows = Vec::new();
        if locked {
            rows.push(secret(t!("form_current").into_owned()));
        }
        rows.push(secret(t!("form_new").into_owned()));
        rows.push(secret(t!("form_again").into_owned()));
        rows.push(OptionRow::fixed(t!("form_strength"), ""));
        let title = t!("form_passphrase_title", name = &target.name);
        Self::Passphrase {
            target,
            locked,
            form: OptionForm::new(title, rows).with_hint(t!("form_passphrase_hint")),
        }
    }

    pub fn unlock(target: Target) -> Self {
        let title = t!("form_unlock_title", name = &target.name);
        Self::Unlock {
            target,
            form: OptionForm::new(title, vec![secret(t!("form_passphrase").into_owned())]),
        }
    }

    fn form(&self) -> &OptionForm {
        match self {
            Self::Generate { form, .. }
            | Self::Comment { form, .. }
            | Self::Passphrase { form, .. }
            | Self::Unlock { form, .. } => form,
        }
    }

    fn form_mut(&mut self) -> &mut OptionForm {
        match self {
            Self::Generate { form, .. }
            | Self::Comment { form, .. }
            | Self::Passphrase { form, .. }
            | Self::Unlock { form, .. } => form,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect) {
        self.form().draw(frame, area);
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Outcome {
        let outcome = match self.form_mut().handle_key(code) {
            OptionOutcome::Cancelled => Outcome::Cancelled,
            OptionOutcome::Review => self.review(),
            OptionOutcome::Open | OptionOutcome::Apply => Outcome::Open,
        };
        self.show_strength();
        outcome
    }

    /// Under the box where a new passphrase is typed, how strong it is. It only tells: a key
    /// may have none, or a weak one, if the user wants.
    fn show_strength(&mut self) {
        match self {
            Self::Generate { form, .. } => {
                let own = [form.typed(0).to_owned(), form.typed(2).to_owned()];
                let own: Vec<&str> = own.iter().map(String::as_str).collect();
                let shown = sysdeck_strength::describe(form.typed(3), &own);
                form.set_text(STRENGTH_OF_NEW, &shown);
            }
            Self::Passphrase {
                target,
                locked,
                form,
            } => {
                let new = usize::from(*locked);
                let shown = sysdeck_strength::describe(form.typed(new), &[&target.name]);
                form.set_text(new + 2, &shown);
            }
            Self::Comment { .. } | Self::Unlock { .. } => {}
        }
    }

    fn review(&mut self) -> Outcome {
        match self {
            Self::Generate { form, taken } => review_generate(form, taken),
            Self::Comment { target, form } => Outcome::Send(Command::SetComment {
                name: target.name.clone(),
                fingerprint: target.fingerprint.clone(),
                comment: form.typed(0).trim().to_owned(),
            }),
            Self::Passphrase {
                target,
                locked,
                form,
            } => review_passphrase(target, *locked, form),
            Self::Unlock { target, form } => Outcome::Send(Command::AddToAgent {
                name: target.name.clone(),
                fingerprint: target.fingerprint.clone(),
                passphrase: Passphrase::new(form.typed(0)),
            }),
        }
    }
}

fn review_generate(form: &mut OptionForm, taken: &[String]) -> Outcome {
    let name = form.typed(0).to_owned();
    if !is_name(&name) {
        form.refuse(0, t!("form_bad_name"));
        return Outcome::Open;
    }
    if taken.contains(&name) {
        form.refuse(0, t!("form_taken", name = &name));
        return Outcome::Open;
    }
    if form.typed(3) != form.typed(4) {
        form.refuse(4, t!("form_mismatch"));
        return Outcome::Open;
    }
    Outcome::Send(Command::Generate(Spec {
        name,
        kind: KINDS
            .get(form.chosen(1))
            .map_or(Kind::Ed25519, |(kind, _)| *kind),
        comment: form.typed(2).trim().to_owned(),
        passphrase: Passphrase::new(form.typed(3)),
    }))
}

fn review_passphrase(target: &Target, locked: bool, form: &mut OptionForm) -> Outcome {
    let first = usize::from(locked);
    if form.typed(first) != form.typed(first + 1) {
        form.refuse(first + 1, t!("form_mismatch"));
        return Outcome::Open;
    }
    Outcome::Send(Command::ChangePassphrase {
        name: target.name.clone(),
        fingerprint: target.fingerprint.clone(),
        old: Passphrase::new(if locked { form.typed(0) } else { "" }),
        new: Passphrase::new(form.typed(first)),
    })
}

#[cfg(test)]
mod tests;
