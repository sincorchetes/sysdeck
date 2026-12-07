//! Key handling for firmware confirmation modals (`YesNo`, `CabPath`, and `ConfirmId`).

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome, OptionOutcome};

use super::{FirmwarePanel, Modal};
use crate::{
    backend::Action,
    safety::{self, DevicePin},
};

impl FirmwarePanel {
    pub(super) fn modal_key(&mut self, code: KeyCode) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::YesNo {
                action,
                flashing,
                mut form,
            } => {
                if form.handle_key(code) == OptionOutcome::Apply {
                    self.send(action, flashing.then_some("flashing"));
                }
            }
            Modal::CabPath {
                dev_name,
                short_id,
                pin,
                mut form,
            } => match form.handle_key(code) {
                LineOutcome::Open => {
                    self.modal = Some(Modal::CabPath {
                        dev_name,
                        short_id,
                        pin,
                        form,
                    });
                }
                LineOutcome::Cancelled => {}
                LineOutcome::Submit(typed) => {
                    let path = typed.trim().to_owned();
                    let checked = self
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.device(&pin.device_id).map(|d| (s, d)))
                        .filter(|(_, d)| pin.matches(d))
                        .map(|(s, d)| safety::check_local_install(&s.daemon, d, &path));
                    let new_pin = match checked {
                        None => {
                            self.notice =
                                Some((t!("device_gone", token = short_id).into_owned(), false));
                            return;
                        }
                        Some(Err(denial)) => return self.deny(&dev_name, denial),
                        Some(Ok(p)) => p,
                    };
                    let confirm = LineForm::new(
                        t!("confirm_flash_title", name = dev_name),
                        t!(
                            "confirm_flash_prompt",
                            token = short_id,
                            what = path,
                            name = dev_name
                        ),
                    );
                    self.modal = Some(Modal::ConfirmId {
                        expected: short_id,
                        pin: new_pin.clone(),
                        action: Action::InstallLocal {
                            pin: new_pin,
                            cab_path: path,
                        },
                        form: confirm,
                    });
                }
            },
            Modal::ConfirmId {
                expected,
                pin,
                action,
                mut form,
            } => match form.handle_key(code) {
                LineOutcome::Open => {
                    self.modal = Some(Modal::ConfirmId {
                        expected,
                        pin,
                        action,
                        form,
                    });
                }
                LineOutcome::Cancelled => {
                    self.notice = Some((t!("confirm_cancelled").into_owned(), false));
                }
                LineOutcome::Submit(typed) => {
                    if !typed.trim().eq_ignore_ascii_case(&expected) {
                        self.notice = Some((
                            t!("confirm_not_typed", expected = expected).into_owned(),
                            false,
                        ));
                    } else if !self.pin_still_matches(&pin) {
                        self.notice =
                            Some((t!("device_gone", token = expected).into_owned(), false));
                    } else {
                        self.send(action, Some("flashing"));
                    }
                }
            },
        }
    }

    fn pin_still_matches(&self, pin: &DevicePin) -> bool {
        self.snapshot
            .as_ref()
            .and_then(|s| s.device(&pin.device_id))
            .is_some_and(|live| pin.matches(live))
    }
}
