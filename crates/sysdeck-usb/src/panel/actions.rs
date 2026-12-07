//! Opening USBGuard policy prompts, HID/Reject typed-ID confirmations, and Thunderbolt
//! authorization / enrollment / forgetting modals.

use rust_i18n::t;
use sysdeck_panel::{LineForm, OptionForm, OptionRow};

use super::{Modal, PolicyContext, Row, UsbPanel};
use crate::{
    backend::Action,
    model::{GuardTarget, UsbClass, UsbDevice, UsbGuardState},
    safety::{self, ConfirmKind, Denial, UsbGuardPin},
};

impl UsbPanel {
    fn deny(&mut self, denial: Denial) {
        let msg = match denial {
            Denial::NoUsbGuard => t!("deny_no_usbguard"),
            Denial::RootHub => t!("deny_root_hub"),
            Denial::BoltHost => t!("deny_bolt_host"),
            Denial::InvalidBoltId => t!("deny_bolt_invalid"),
            Denial::Disconnected => t!("deny_disconnected"),
            Denial::AlreadyAuthorized => t!("deny_already_auth"),
            Denial::AlreadyStored => t!("deny_already_stored"),
            Denial::NotStored => t!("deny_not_stored"),
        };
        self.notice = Some((msg.into_owned(), false));
    }

    pub(super) fn unlock_guard(&mut self) {
        self.send(Action::UnlockGuard, false);
    }

    pub(super) fn allow_or_authorize(&mut self) {
        if self
            .snapshot
            .as_ref()
            .is_some_and(|s| s.usbguard == UsbGuardState::Locked)
            && matches!(self.current(), Some(Row::Usb(_)))
        {
            self.unlock_guard();
            return;
        }
        match self.current() {
            Some(Row::Usb(_)) => self.usb_quick_policy(GuardTarget::Allow),
            Some(Row::Bolt(b)) => {
                let b = b.clone();
                let iommu = self.snapshot.as_ref().and_then(|s| match &s.bolt {
                    crate::model::BoltState::Active { iommu, .. } => *iommu,
                    crate::model::BoltState::Absent => None,
                });
                let key = match iommu {
                    Some(true) => "ask_bolt_auth_iommu_on",
                    Some(false) => "ask_bolt_auth_iommu_off",
                    None => "ask_bolt_auth",
                };
                match safety::check_bolt_authorize(&b) {
                    Ok(pin) => self.open_yes_no(
                        b.display_name(),
                        t!(key, name = b.display_name()).into_owned(),
                        Action::BoltAuthorize { pin },
                        false,
                    ),
                    Err(d) => self.deny(d),
                }
            }
            None => {}
        }
    }

    pub(super) fn usb_quick_policy(&mut self, target: GuardTarget) {
        let Some(Row::Usb(dev)) = self.current() else {
            self.notice = Some((t!("deny_select_usb").into_owned(), false));
            return;
        };
        let dev = dev.clone();
        self.prepare_usb_policy(&dev, target, false);
    }

    fn prepare_usb_policy(&mut self, dev: &UsbDevice, target: GuardTarget, want_permanent: bool) {
        let confirm = match safety::check_usb_policy(dev, target) {
            Ok(c) => c,
            Err(d) => return self.deny(d),
        };
        let Some(pin) = UsbGuardPin::of(dev) else {
            return self.deny(Denial::NoUsbGuard);
        };
        let permanent = want_permanent && !self.declarative;
        let note_nixos = want_permanent && self.declarative;
        let action = Action::UsbPolicy {
            pin,
            target,
            permanent,
        };
        let name = dev.display_name();
        let token = safety::confirm_token(dev);
        match confirm {
            ConfirmKind::YesNo => {
                let key = if target == GuardTarget::Allow {
                    "ask_usb_allow"
                } else {
                    "ask_usb_block"
                };
                let q = t!(key, name = name, id = token).into_owned();
                self.open_yes_no(name, q, action, note_nixos);
            }
            ConfirmKind::TypeId => {
                let form = LineForm::new(
                    t!("confirm_usb_title", action = target.word(), name = name),
                    t!("confirm_usb_prompt", token = token),
                );
                self.modal = Some(Modal::ConfirmId {
                    expected: token,
                    action,
                    note_nixos,
                    form,
                });
            }
        }
    }

    pub(super) fn open_policy_form(&mut self) {
        let Some(Row::Usb(dev)) = self.current() else {
            self.notice = Some((t!("deny_select_usb").into_owned(), false));
            return;
        };
        let dev = dev.clone();
        let Some(pin) = UsbGuardPin::of(&dev) else {
            return self.deny(Denial::NoUsbGuard);
        };
        let choices = vec![
            t!("target_allow").into_owned(),
            t!("target_block").into_owned(),
            t!("target_reject").into_owned(),
        ];
        let initial = match dev.guard_target {
            Some(GuardTarget::Block) => 1,
            Some(GuardTarget::Reject) => 2,
            _ => 0,
        };
        let mut rows = vec![OptionRow::choice(t!("row_target"), choices, initial)];
        if !self.declarative {
            rows.push(OptionRow::toggle(t!("row_permanent"), false));
        }
        let name = dev.display_name();
        let form =
            OptionForm::new(t!("policy_title", name = name), rows).with_hint(t!("policy_hint"));
        let ctx = PolicyContext {
            dev_name: name,
            dev_token: safety::confirm_token(&dev),
            risky_block: dev.has_class(UsbClass::Hid) || dev.has_class(UsbClass::Storage),
            is_root_hub: dev.is_root_hub,
            pin,
        };
        self.modal = Some(Modal::Policy { ctx, form });
    }

    pub(super) fn bolt_enroll(&mut self) {
        let Some(Row::Bolt(b)) = self.current() else {
            self.notice = Some((t!("deny_select_bolt").into_owned(), false));
            return;
        };
        let b = b.clone();
        match safety::check_bolt_enroll(&b) {
            Ok(pin) => self.open_yes_no(
                b.display_name(),
                t!("ask_bolt_enroll", name = b.display_name()).into_owned(),
                Action::BoltEnroll { pin },
                false,
            ),
            Err(d) => self.deny(d),
        }
    }

    pub(super) fn bolt_forget(&mut self) {
        let Some(Row::Bolt(b)) = self.current() else {
            self.notice = Some((t!("deny_select_bolt").into_owned(), false));
            return;
        };
        let b = b.clone();
        match safety::check_bolt_forget(&b) {
            Ok(pin) => self.open_yes_no(
                b.display_name(),
                t!("ask_bolt_forget", name = b.display_name()).into_owned(),
                Action::BoltForget { pin },
                false,
            ),
            Err(d) => self.deny(d),
        }
    }

    fn open_yes_no(&mut self, title: String, question: String, action: Action, note_nixos: bool) {
        let mut form = OptionForm::new(title.clone(), vec![OptionRow::fixed(t!("f_name"), title)]);
        form.ask(question);
        self.modal = Some(Modal::YesNo {
            action,
            note_nixos,
            form,
        });
    }
}
