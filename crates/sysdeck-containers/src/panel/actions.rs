//! Actions for container lifecycle, engine switching, log viewing, Terminal shell handoff, and
//! confirmed removal of stopped containers and unused images.

use rust_i18n::t;
use sysdeck_panel::{LineForm, OptionForm, OptionRow};

use super::{ContainersPanel, Modal, PendingConfirm, Row};
use crate::{
    backend::Action,
    job::Request,
    safety::{self, Denial},
};

impl ContainersPanel {
    pub(super) fn deny(&mut self, name: &str, denial: Denial) {
        let msg = match denial {
            Denial::InvalidId => t!("deny_invalid_id"),
            Denial::AlreadyRunning => t!("deny_already_running", name = name),
            Denial::NotRunning => t!("deny_not_running", name = name),
            Denial::RunningMustStopFirst => t!("deny_stop_first", name = name),
            Denial::ImageInUse => t!("deny_image_in_use", name = name),
        };
        self.notice = Some((msg.into_owned(), false));
    }

    pub(super) fn switch_engine(&mut self) {
        let Some(snap) = &self.snapshot else {
            return;
        };
        if snap.engines.len() <= 1 {
            self.notice = Some((t!("single_engine").into_owned(), false));
            return;
        }
        let next = (snap.active + 1) % snap.engines.len();
        let label = snap.engines[next].label();
        if self.send(Request::Act(Action::SwitchEngine(next)), None) {
            self.notice = Some((t!("switched_engine", engine = label).into_owned(), true));
        }
    }

    pub(super) fn ask_start(&mut self) {
        let Some(c) = self.current_container().cloned() else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        match safety::check_start(&c) {
            Ok(id) => self.open_yes_no(
                name.clone(),
                t!("ask_start", name = name).into_owned(),
                PendingConfirm::Backend(Action::Start(id)),
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn ask_stop(&mut self) {
        let Some(c) = self.current_container().cloned() else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        match safety::check_stop(&c) {
            Ok(id) => self.open_yes_no(
                name.clone(),
                t!("ask_stop", name = name).into_owned(),
                PendingConfirm::Backend(Action::Stop(id)),
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn ask_restart(&mut self) {
        let Some(c) = self.current_container().cloned() else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        match safety::check_restart(&c) {
            Ok(id) => self.open_yes_no(
                name.clone(),
                t!("ask_restart", name = name).into_owned(),
                PendingConfirm::Backend(Action::Restart(id)),
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn ask_pause_toggle(&mut self) {
        let Some(c) = self.current_container().cloned() else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        match safety::check_pause_toggle(&c) {
            Ok((id, true)) => self.open_yes_no(
                name.clone(),
                t!("ask_pause", name = name).into_owned(),
                PendingConfirm::Backend(Action::Pause(id)),
            ),
            Ok((id, false)) => self.open_yes_no(
                name.clone(),
                t!("ask_unpause", name = name).into_owned(),
                PendingConfirm::Backend(Action::Unpause(id)),
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn open_logs(&mut self) {
        let Some(c) = self.current_container().cloned() else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        if !safety::valid_hex_id(&c.id) {
            return self.deny(&name, Denial::InvalidId);
        }
        self.send(Request::Logs { id: c.id, name }, Some("fetching_logs"));
    }

    pub(super) fn ask_shell(&mut self) {
        let (Some(snap), Some(c)) = (self.snapshot.as_ref(), self.current_container().cloned())
        else {
            self.notice = Some((t!("deny_select_container").into_owned(), false));
            return;
        };
        let name = c.display_name();
        let rootless = snap.info.is_rootless();
        let cmd = match safety::exec_shell_command(snap.info.endpoint.kind, &c) {
            Ok(cmd) => cmd,
            Err(d) => return self.deny(&name, d),
        };
        let q = if rootless {
            t!("ask_shell", cmd = cmd)
        } else {
            t!("ask_shell_rootful", cmd = cmd)
        }
        .into_owned();
        self.open_yes_no(name, q, PendingConfirm::TerminalCommand(cmd));
    }

    pub(super) fn ask_remove(&mut self) {
        let (Some(snap), Some(row)) = (self.snapshot.as_ref(), self.current()) else {
            return;
        };
        match row {
            Row::Container(c) => {
                let c = c.clone();
                let name = c.display_name();
                match safety::check_remove_container(&c) {
                    Ok(pin) => {
                        let expected = pin.short_id.clone();
                        let form = LineForm::new(
                            t!("confirm_rm_title", name = name),
                            t!("confirm_rm_container", token = expected, name = name),
                        );
                        self.modal = Some(Modal::ConfirmId {
                            expected,
                            pin,
                            is_image: false,
                            form,
                        });
                    }
                    Err(d) => self.deny(&name, d),
                }
            }
            Row::Image(img) => {
                let img = img.clone();
                let name = img.primary_tag();
                match safety::check_remove_image(snap, &img) {
                    Ok(pin) => {
                        let expected = pin.short_id.clone();
                        let form = LineForm::new(
                            t!("confirm_rm_title", name = name),
                            t!("confirm_rm_image", token = expected, name = name),
                        );
                        self.modal = Some(Modal::ConfirmId {
                            expected,
                            pin,
                            is_image: true,
                            form,
                        });
                    }
                    Err(d) => self.deny(&name, d),
                }
            }
        }
    }

    fn open_yes_no(&mut self, title: String, question: String, pending: PendingConfirm) {
        let rows = vec![OptionRow::fixed(t!("f_name"), title.clone())];
        let mut form = OptionForm::new(title, rows).showing_whole_values();
        form.ask(question);
        self.modal = Some(Modal::YesNo { pending, form });
    }
}
