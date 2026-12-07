//! Actions for LVFS metadata refresh, remote upgrades, local `.cab` flashing, activation,
//! unlocking, verification, and clearing update errors.

use rust_i18n::t;
use sysdeck_panel::{LineForm, OptionForm, OptionRow};

use super::{FirmwarePanel, Modal};
use crate::{
    backend::Action,
    safety::{self, Denial, DevicePin},
};

impl FirmwarePanel {
    pub(super) fn deny(&mut self, name: &str, denial: Denial) {
        let msg = match denial {
            Denial::InvalidId => t!("deny_invalid_id"),
            Denial::InvalidHttpsUrl => t!("deny_invalid_url"),
            Denial::InvalidLocalPath => t!("deny_invalid_path"),
            Denial::Locked => t!("deny_locked", name = name),
            Denial::NotUpdatable => t!("deny_not_updatable", name = name),
            Denial::NoUpgrade => t!("deny_no_upgrade", name = name),
            Denial::NeedsAcPower => t!("deny_needs_ac", name = name),
            Denial::LowBattery { level, min } => t!("deny_low_battery", level = level, min = min),
            Denial::NotPendingActivation => t!("deny_not_activation", name = name),
            Denial::NotLocked => t!("deny_not_locked", name = name),
        };
        self.notice = Some((msg.into_owned(), false));
    }

    pub(super) fn refresh_metadata(&mut self) {
        self.send(Action::RefreshMetadata, Some("refreshing"));
    }

    pub(super) fn ask_upgrade(&mut self) {
        let (Some(snap), Some(dev)) = (self.snapshot.as_ref(), self.current_device().cloned())
        else {
            self.notice = Some((t!("deny_select_device").into_owned(), false));
            return;
        };
        let name = dev.display_name();
        let (pin, rel) = match safety::check_upgrade(&snap.daemon, &dev) {
            Ok((p, r)) => (p, r.clone()),
            Err(d) => return self.deny(&name, d),
        };
        let action = Action::Upgrade {
            pin: pin.clone(),
            download_uri: rel.download_uri,
        };
        if !snap.daemon.only_trusted {
            let short = dev.short_id();
            let form = LineForm::new(
                t!("confirm_flash_title", name = name),
                t!(
                    "confirm_untrusted_prompt",
                    token = short,
                    what = rel.version,
                    name = name
                ),
            );
            self.modal = Some(Modal::ConfirmId {
                expected: short,
                pin,
                action,
                form,
            });
            return;
        }
        let mut rows = vec![
            OptionRow::fixed(t!("f_device"), name.clone()),
            OptionRow::fixed(
                t!("f_version"),
                format!("{} → {}", dev.version, rel.version),
            ),
        ];
        if dev.needs_shutdown() {
            rows.push(OptionRow::fixed(t!("f_flags"), t!("note_shutdown")));
        } else if dev.needs_reboot() {
            rows.push(OptionRow::fixed(t!("f_flags"), t!("note_reboot")));
        }
        self.open_rows_yes_no(name, rows, t!("ask_upgrade").into_owned(), action, true);
    }

    pub(super) fn open_local_cab(&mut self) {
        let (Some(snap), Some(dev)) = (self.snapshot.as_ref(), self.current_device().cloned())
        else {
            self.notice = Some((t!("deny_select_device").into_owned(), false));
            return;
        };
        let name = dev.display_name();
        if dev.is_locked() {
            return self.deny(&name, Denial::Locked);
        }
        if !dev.is_updatable() {
            return self.deny(&name, Denial::NotUpdatable);
        }
        if let Err(d) = safety::check_power_for_flash(&snap.daemon, &dev) {
            return self.deny(&name, d);
        }
        let Ok(pin) = DevicePin::of(&dev) else {
            return self.deny(&name, Denial::InvalidId);
        };
        let form = LineForm::new(t!("cab_path_title", name = name), t!("cab_path_prompt"));
        self.modal = Some(Modal::CabPath {
            dev_name: name,
            short_id: dev.short_id(),
            pin,
            form,
        });
    }

    pub(super) fn ask_activate(&mut self) {
        let Some(dev) = self.current_device().cloned() else {
            self.notice = Some((t!("deny_select_device").into_owned(), false));
            return;
        };
        let name = dev.display_name();
        match safety::check_activate(&dev) {
            Ok(pin) => self.open_yes_no(
                name.clone(),
                t!("ask_activate", name = name).into_owned(),
                Action::Activate { pin },
                false,
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn ask_unlock(&mut self) {
        let Some(dev) = self.current_device().cloned() else {
            self.notice = Some((t!("deny_select_device").into_owned(), false));
            return;
        };
        let name = dev.display_name();
        match safety::check_unlock(&dev) {
            Ok(pin) => self.open_yes_no(
                name.clone(),
                t!("ask_unlock", name = name).into_owned(),
                Action::Unlock { pin },
                false,
            ),
            Err(d) => self.deny(&name, d),
        }
    }

    pub(super) fn verify_device(&mut self) {
        let Some(dev) = self.current_device().cloned() else {
            self.notice = Some((t!("deny_select_device").into_owned(), false));
            return;
        };
        if !safety::valid_fwupd_id(&dev.device_id) {
            return self.deny(&dev.display_name(), Denial::InvalidId);
        }
        self.send(
            Action::Verify {
                device_id: dev.device_id,
            },
            None,
        );
    }

    pub(super) fn clear_error(&mut self) {
        let Some(dev) = self.current_device().cloned() else {
            return;
        };
        if !dev.update_error.is_empty() && safety::valid_fwupd_id(&dev.device_id) {
            self.send(
                Action::ClearResults {
                    device_id: dev.device_id,
                },
                None,
            );
        }
    }

    fn open_yes_no(&mut self, title: String, question: String, action: Action, flashing: bool) {
        let rows = vec![OptionRow::fixed(t!("f_device"), title.clone())];
        self.open_rows_yes_no(title, rows, question, action, flashing);
    }

    fn open_rows_yes_no(
        &mut self,
        title: String,
        rows: Vec<OptionRow>,
        question: String,
        action: Action,
        flashing: bool,
    ) {
        let mut form = OptionForm::new(title, rows).showing_whole_values();
        form.ask(question);
        self.modal = Some(Modal::YesNo {
            action,
            flashing,
            form,
        });
    }
}
