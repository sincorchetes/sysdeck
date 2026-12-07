//! Key handling and submission for `YesNo`, `Policy`, and `ConfirmId` modals.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, LineOutcome, OptionForm, OptionOutcome};

use super::{Modal, PolicyContext, UsbPanel};
use crate::{backend::Action, model::GuardTarget};

const TARGETS: [GuardTarget; 3] = [GuardTarget::Allow, GuardTarget::Block, GuardTarget::Reject];

impl UsbPanel {
    pub(super) fn modal_key(&mut self, code: KeyCode) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::YesNo {
                action,
                note_nixos,
                mut form,
            } => {
                if form.handle_key(code) == OptionOutcome::Apply {
                    self.send(action, note_nixos);
                }
            }
            Modal::Policy { ctx, mut form } => self.policy_form_key(ctx, &mut form, code),
            Modal::ConfirmId {
                expected,
                action,
                note_nixos,
                mut form,
            } => match form.handle_key(code) {
                LineOutcome::Open => {
                    self.modal = Some(Modal::ConfirmId {
                        expected,
                        action,
                        note_nixos,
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
                    } else if !self.action_target_present(&action) {
                        self.notice =
                            Some((t!("device_gone", token = expected).into_owned(), false));
                    } else {
                        self.send(action, note_nixos);
                    }
                }
            },
        }
    }

    fn action_target_present(&self, action: &Action) -> bool {
        let Some(snap) = &self.snapshot else {
            return false;
        };
        match action {
            Action::UsbPolicy { pin, .. } => snap.usb.iter().any(|d| {
                d.guard_id == Some(pin.guard_id)
                    && d.vendor_id == pin.vendor_id
                    && d.product_id == pin.product_id
            }),
            _ => true,
        }
    }

    fn policy_form_key(&mut self, ctx: PolicyContext, form: &mut OptionForm, code: KeyCode) {
        match form.handle_key(code) {
            OptionOutcome::Open => {
                self.modal = Some(Modal::Policy {
                    ctx,
                    form: std::mem::replace(form, OptionForm::new("", Vec::new())),
                });
            }
            OptionOutcome::Cancelled => {}
            OptionOutcome::Review => {
                let target = TARGETS[form.chosen(0)];
                if ctx.is_root_hub && target != GuardTarget::Allow {
                    form.refuse(0, t!("deny_root_hub"));
                } else {
                    let key = if target == GuardTarget::Allow {
                        "ask_usb_allow"
                    } else {
                        "ask_usb_block"
                    };
                    form.ask(t!(key, name = ctx.dev_name, id = ctx.dev_token));
                }
                self.modal = Some(Modal::Policy {
                    ctx,
                    form: std::mem::replace(form, OptionForm::new("", Vec::new())),
                });
            }
            OptionOutcome::Apply => {
                let target = TARGETS[form.chosen(0)];
                if ctx.is_root_hub && target != GuardTarget::Allow {
                    return;
                }
                let permanent = !self.declarative && form.toggled(1);
                let note_nixos = self.declarative;
                let action = Action::UsbPolicy {
                    pin: ctx.pin,
                    target,
                    permanent,
                };
                if target == GuardTarget::Reject
                    || (target == GuardTarget::Block && ctx.risky_block)
                {
                    let confirm = LineForm::new(
                        t!(
                            "confirm_usb_title",
                            action = target.word(),
                            name = ctx.dev_name
                        ),
                        t!("confirm_usb_prompt", token = ctx.dev_token),
                    );
                    self.modal = Some(Modal::ConfirmId {
                        expected: ctx.dev_token,
                        action,
                        note_nixos,
                        form: confirm,
                    });
                } else {
                    self.send(action, note_nixos);
                }
            }
        }
    }
}
