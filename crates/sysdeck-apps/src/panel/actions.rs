//! Actions for launching apps, pinning `.desktop` entries, creating/editing/deleting custom
//! favorites, filtering, and stopping transient `app-sysdeck-*.service` units.

use rust_i18n::t;
use sysdeck_core::{
    app_gpu::{desktop_key, favorite_key},
    favorite_app::{FavoriteApp, MAX_NAME, format_terminal_command},
};
use sysdeck_panel::{LineForm, OptionForm, OptionRow};

use super::{AppsPanel, Modal, PendingConfirm, Row};
use crate::{backend::Action, job::Request};

/// A program the cursor is on, as it is started.
pub(super) struct Launchable {
    /// What the card chosen for it is kept under.
    pub(super) key: String,
    pub(super) name: String,
    pub(super) program: String,
    pub(super) args: Vec<String>,
    /// Whether it needs a terminal.
    pub(super) terminal: bool,
}

impl AppsPanel {
    /// What the row under the cursor starts. A running unit starts nothing.
    pub(super) fn launchable(&self) -> Option<Launchable> {
        let (key, name, program, args, terminal) = match self.current()? {
            Row::CustomFav(f) => (
                favorite_key(&f.name),
                f.name.clone(),
                f.program.clone(),
                f.args.clone(),
                f.terminal,
            ),
            Row::PinnedFav(a) | Row::Catalog(a) => (
                desktop_key(&a.desktop_id),
                a.name.clone(),
                a.program.clone(),
                a.args.clone(),
                a.terminal,
            ),
            Row::Running(_) => return None,
        };
        Some(Launchable {
            key,
            name,
            program,
            args,
            terminal,
        })
    }

    pub(super) fn launch_selected(&mut self) {
        let Some(Launchable {
            key,
            name,
            program,
            args,
            terminal,
        }) = self.launchable()
        else {
            return;
        };
        if terminal {
            match format_terminal_command(&program, &args) {
                Ok(cmd) => {
                    let q = t!("ask_terminal_launch", cmd = cmd).into_owned();
                    self.open_yes_no(name, q, PendingConfirm::TerminalCommand(cmd));
                }
                Err(_) => {
                    self.notice = Some((t!("err_program").into_owned(), false));
                }
            }
        } else {
            self.send(Request::Act(Action::LaunchTransient {
                name,
                program,
                args,
                gpu: self.saved_gpu(&key),
            }));
        }
    }

    pub(super) fn toggle_pin(&mut self) {
        match self.current() {
            Some(Row::PinnedFav(a) | Row::Catalog(a)) => {
                let (desktop_id, name) = (a.desktop_id.clone(), a.name.clone());
                self.send(Request::Act(Action::TogglePin { desktop_id, name }));
            }
            Some(Row::CustomFav(_)) => {
                self.notice = Some((t!("deny_not_desktop").into_owned(), false));
            }
            Some(Row::Running(_)) | None => {}
        }
    }

    pub(super) fn open_new_favorite(&mut self) {
        let form = favorite_form(t!("form_new_title").into_owned(), "", "", false);
        self.modal = Some(Modal::EditFavorite {
            replacing: None,
            staged: None,
            form,
        });
    }

    pub(super) fn open_edit_favorite(&mut self) {
        let Some(Row::CustomFav(f)) = self.current() else {
            self.notice = Some((t!("deny_not_custom").into_owned(), false));
            return;
        };
        let f = f.clone();
        let title = t!("form_edit_title", name = f.name).into_owned();
        let form = favorite_form(title, &f.name, &f.command_display(), f.terminal);
        self.modal = Some(Modal::EditFavorite {
            replacing: Some(f.name),
            staged: None,
            form,
        });
    }

    pub(super) fn ask_delete_favorite(&mut self) {
        let Some(Row::CustomFav(f)) = self.current() else {
            self.notice = Some((t!("deny_not_custom").into_owned(), false));
            return;
        };
        let name = f.name.clone();
        let q = t!("ask_delete_fav", name = name).into_owned();
        self.open_yes_no(
            name.clone(),
            q,
            PendingConfirm::Backend(Action::DeleteFavorite(name)),
        );
    }

    pub(super) fn ask_stop_unit(&mut self) {
        let Some(Row::Running(u)) = self.current() else {
            self.notice = Some((t!("deny_not_running").into_owned(), false));
            return;
        };
        let unit = u.unit.clone();
        let q = t!("ask_stop_unit", unit = unit).into_owned();
        self.open_yes_no(
            unit.clone(),
            q,
            PendingConfirm::Backend(Action::StopUnit(unit)),
        );
    }

    pub(super) fn clear_failed_or_filter(&mut self) {
        if let Some(Row::Running(u)) = self.current() {
            if u.is_failed() {
                let unit = u.unit.clone();
                self.send(Request::Act(Action::ResetFailed(unit)));
            } else {
                self.notice = Some((t!("deny_not_failed").into_owned(), false));
            }
        } else if !self.filter.is_empty() {
            self.filter.clear();
        }
    }

    pub(super) fn open_filter(&mut self) {
        let form = LineForm::new(t!("filter_title"), t!("filter_prompt"));
        self.modal = Some(Modal::Filter(form));
    }

    fn open_yes_no(&mut self, title: String, question: String, pending: PendingConfirm) {
        let rows = vec![OptionRow::fixed(t!("f_name"), title.clone())];
        let mut form = OptionForm::new(title, rows).showing_whole_values();
        form.ask(question);
        self.modal = Some(Modal::YesNo { pending, form });
    }
}

fn favorite_form(title: String, name: &str, cmd: &str, terminal: bool) -> OptionForm {
    OptionForm::new(
        title,
        vec![
            OptionRow::text(
                t!("form_name"),
                name,
                |c| !c.is_control(),
                MAX_NAME,
                t!("form_empty"),
            ),
            OptionRow::text(
                t!("form_command"),
                cmd,
                |c| !c.is_control(),
                256,
                t!("form_empty"),
            ),
            OptionRow::toggle(t!("form_terminal"), terminal),
        ],
    )
    .with_hint(t!("form_hint"))
    .showing_whole_values()
}

pub(super) fn build_candidate_favorite(form: &OptionForm) -> Result<FavoriteApp, (usize, String)> {
    use sysdeck_core::favorite_app::{AppError, parse_exec_line, valid_name};

    let name = form.typed(0).trim().to_owned();
    if !valid_name(&name) {
        return Err((0, t!("err_name").into_owned()));
    }
    let (program, args) = parse_exec_line(form.typed(1).trim()).map_err(|e| {
        let msg = match e {
            AppError::Name => t!("err_name"),
            AppError::Program => t!("err_program"),
            AppError::Args => t!("err_args"),
            AppError::UnclosedQuote => t!("err_quote"),
        };
        (1, msg.into_owned())
    })?;
    Ok(FavoriteApp {
        name,
        program,
        args,
        terminal: form.toggled(2),
    })
}
