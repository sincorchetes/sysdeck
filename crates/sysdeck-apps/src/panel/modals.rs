//! Key handling for `YesNo`, `Filter`, and `EditFavorite` modals in the Apps panel.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::favorite_app::{SaveAppError, can_save};
use sysdeck_panel::{LineOutcome, OptionOutcome};

use super::{AppsPanel, Modal, PendingConfirm, actions::build_candidate_favorite};
use crate::{backend::Action, job::Request};

impl AppsPanel {
    pub(super) fn modal_key(&mut self, code: KeyCode) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::YesNo { pending, mut form } => {
                if form.handle_key(code) == OptionOutcome::Apply {
                    match pending {
                        PendingConfirm::Backend(action) => {
                            self.send(Request::Act(action));
                        }
                        PendingConfirm::TerminalCommand(cmd) => {
                            self.pending_command = Some(cmd);
                            let said = t!("command_ready").into_owned();
                            let said = self
                                .gpu_gone
                                .take()
                                .map_or(said.clone(), |gone| format!("{said} {gone}"));
                            self.notice = Some((said, true));
                        }
                    }
                }
            }
            Modal::Gpu(pick) => self.gpu_key(pick, code),
            Modal::Filter(mut form) => match form.handle_key(code) {
                LineOutcome::Open => self.modal = Some(Modal::Filter(form)),
                LineOutcome::Cancelled => {}
                LineOutcome::Submit(typed) => {
                    self.filter = typed.trim().to_owned();
                }
            },
            Modal::EditFavorite {
                replacing,
                mut staged,
                mut form,
            } => match form.handle_key(code) {
                OptionOutcome::Cancelled => {}
                OptionOutcome::Open => {
                    staged = None;
                    self.modal = Some(Modal::EditFavorite {
                        replacing,
                        staged,
                        form,
                    });
                }
                OptionOutcome::Review => {
                    match self.validate_favorite(replacing.as_deref(), &form) {
                        Ok(app) => {
                            let q = t!("ask_save_fav", name = app.name).into_owned();
                            form.ask(q);
                            self.modal = Some(Modal::EditFavorite {
                                replacing,
                                staged: Some(app),
                                form,
                            });
                        }
                        Err((row, reason)) => {
                            form.refuse(row, reason);
                            self.modal = Some(Modal::EditFavorite {
                                replacing,
                                staged: None,
                                form,
                            });
                        }
                    }
                }
                OptionOutcome::Apply => {
                    if let Some(app) = staged {
                        self.send(Request::Act(Action::SaveFavorite { replacing, app }));
                    }
                }
            },
        }
    }

    fn validate_favorite(
        &self,
        replacing: Option<&str>,
        form: &sysdeck_panel::OptionForm,
    ) -> Result<sysdeck_core::favorite_app::FavoriteApp, (usize, String)> {
        let app = build_candidate_favorite(form)?;
        let existing = self
            .snapshot
            .as_ref()
            .map(|s| s.custom_favorites.as_slice())
            .unwrap_or(&[]);
        if let Err(err) = can_save(existing, replacing, &app) {
            let (row, msg) = match err {
                SaveAppError::Taken => (0, t!("err_taken").into_owned()),
                SaveAppError::Full => (0, t!("err_full").into_owned()),
                SaveAppError::Invalid(_) => (0, t!("err_name").into_owned()),
            };
            return Err((row, msg));
        }
        Ok(app)
    }
}
