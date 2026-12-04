//! Adding a repository: a form, then its key is fetched and its fingerprint shown, and only a
//! `y` sends it to `sysdeck-repod`, which asks for the password before it does anything.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::{
    daemon::NewRepository,
    repository::{Family, Key, Refusal, Repository},
};
use sysdeck_packagekit::Daemon;
use sysdeck_panel::{OptionForm, OptionOutcome, OptionRow};

use super::{PackagesPanel, Stage};
use crate::{act::Act, fetch, job::Request};

/// The rows that every family has.
const NAME: usize = 0;
const URL: usize = 1;

pub struct AddRepo {
    family: Family,
    pub(crate) form: OptionForm,
}

/// Whether the package manager is one whose repositories can be edited.
pub(super) fn is_dnf(daemon: &Daemon) -> bool {
    family(daemon) == Some(Family::Dnf)
}

/// The package manager PackageKit speaks to, if sysdeck adds repositories for it.
pub(super) fn family(daemon: &Daemon) -> Option<Family> {
    if daemon.declarative() {
        return None;
    }
    match daemon.backend.as_str() {
        "dnf" | "dnf5" | "yum" => Some(Family::Dnf),
        "apt" | "aptcc" => Some(Family::Apt),
        _ => None,
    }
}

fn plain(c: char) -> bool {
    c.is_ascii_graphic()
}

fn rows(family: Family) -> Vec<OptionRow> {
    let text = |label: &str, max: usize| OptionRow::text(label.to_owned(), "", plain, max, "");
    let mut rows = vec![text(&t!("add_name"), 40), text(&t!("add_url"), 300)];
    match family {
        Family::Dnf => rows.push(OptionRow::toggle(t!("add_signed"), true)),
        Family::Apt => {
            rows.push(text(&t!("add_suite"), 64));
            rows.push(OptionRow::text(
                t!("add_components"),
                "",
                |c| c.is_ascii_graphic() || c == ' ',
                200,
                "",
            ));
        }
    }
    rows.push(OptionRow::text(
        t!("add_key"),
        "",
        |c| !c.is_control(),
        512,
        "",
    ));
    rows
}

/// The row of the key, the last one.
fn key_row(family: Family) -> usize {
    match family {
        Family::Dnf => 3,
        Family::Apt => 4,
    }
}

/// What the form says, checked with the same rules the service uses; or the row to blame.
fn read(add: &AddRepo) -> Result<(NewRepository, String), (usize, String)> {
    let form = &add.form;
    let (suite, components, signed) = match add.family {
        Family::Dnf => (String::new(), vec![], form.toggled(2)),
        Family::Apt => (
            form.typed(2).to_owned(),
            form.typed(3)
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
            true,
        ),
    };
    let new = NewRepository {
        name: form.typed(NAME).to_owned(),
        url: form.typed(URL).to_owned(),
        suite,
        components,
        signed_metadata: signed,
        key: vec![],
    };
    Repository::new(
        add.family,
        &new.name,
        &new.url,
        &new.suite,
        &new.components,
        signed,
    )
    .map_err(|refusal| {
        let (row, reason) = match refusal {
            Refusal::Name => (NAME, t!("bad_name")),
            Refusal::Url => (URL, t!("bad_url")),
            Refusal::Suite => (2, t!("bad_suite")),
            Refusal::Components => (3, t!("bad_components")),
            Refusal::Key | Refusal::Value => (NAME, t!("bad_value")),
        };
        (row, reason.into_owned())
    })?;
    let from = form.typed(key_row(add.family)).trim().to_owned();
    if !fetch::is_source(&from) {
        return Err((key_row(add.family), t!("bad_key").into_owned()));
    }
    Ok((new, from))
}

impl PackagesPanel {
    pub(super) fn open_add_repo(&mut self) {
        if self.declarative() {
            self.notice = Some((t!("declarative_refused").into_owned(), false));
            return;
        }
        let Some(family) = self.daemon.as_ref().and_then(family) else {
            self.notice = Some((t!("add_unsupported").into_owned(), false));
            return;
        };
        let form = OptionForm::new(t!("add_title"), rows(family)).with_hint(t!("add_hint"));
        self.adding = Some(AddRepo { family, form });
    }

    pub(super) fn type_in_add(&mut self, code: KeyCode) {
        let Some(add) = &mut self.adding else {
            return;
        };
        match add.form.handle_key(code) {
            OptionOutcome::Cancelled => self.adding = None,
            OptionOutcome::Review => match read(add) {
                Err((row, reason)) => add.form.refuse(row, reason),
                Ok((new, from)) => {
                    if self.send(Request::Key(from)) {
                        self.stage = Stage::Fetching(new);
                    }
                }
            },
            OptionOutcome::Open | OptionOutcome::Apply => {}
        }
    }

    /// The key came: the user is shown which one it is before anything is asked.
    pub(super) fn take_key(&mut self, result: Result<Key, String>) {
        let Stage::Fetching(new) = &self.stage else {
            return;
        };
        match result {
            Ok(key) => {
                let act = Act::AddRepo {
                    new: NewRepository {
                        key: key.armored().into_bytes(),
                        ..new.clone()
                    },
                    fingerprint: key.fingerprint(),
                };
                self.adding = None;
                self.stage = Stage::Confirming(act, None);
            }
            Err(reason) => {
                // The form stays, to correct where the key comes from.
                self.stage = Stage::Idle;
                self.notice = Some((t!("failed", error = reason).into_owned(), false));
            }
        }
    }
}
