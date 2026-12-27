//! Immediate actions, LUKS unlock/lock, drive power-off, SMART refresh, and modal key routing.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_core::typed::Typed;
use sysdeck_panel::{LineForm, LineOutcome, SecretForm, SecretOutcome};

use super::{DisksPanel, Modal, Row, SecretPurpose};
use crate::{
    safety::{self, Denial},
    storage::{Action, TargetGuard},
};

impl DisksPanel {
    pub(super) fn deny(&mut self, name: &str, denial: Denial) {
        let msg = match denial {
            Denial::CriticalMount => t!("deny_critical", name = name),
            Denial::InUse => t!("deny_in_use", name = name),
            Denial::ReadOnly => t!("deny_read_only", name = name),
            Denial::PartitionedDisk => t!("deny_partitioned", name = name),
            Denial::NotPartition => t!("deny_not_partition"),
            Denial::NotResizable => t!("deny_not_resizable", name = name),
            Denial::CannotShrinkXfs => t!("deny_shrink_xfs"),
            Denial::NotRemovable => t!("deny_not_removable"),
            Denial::MbrLimit => t!("deny_mbr_limit"),
            Denial::NotMounted => t!("deny_select_mountable"),
            Denial::PoolMember => t!("deny_pool_member", name = name),
        };
        self.notice = Some((msg.into_owned(), false));
    }

    pub(super) fn activate_row(&mut self) {
        match self.current() {
            Some(Row::Gap { .. }) => self.open_new_partition(),
            Some(Row::Block { block, .. }) if block.is_encrypted && !block.has_filesystem => {
                self.toggle_luks();
            }
            Some(Row::Block { .. }) => self.toggle_mount(None),
            _ => {}
        }
    }

    /// Mounts or unmounts a filesystem (or starts/stops swap). `want` is `Some(true)` for `m`,
    /// `Some(false)` for `u`, and `None` to toggle on `Enter`.
    pub(super) fn toggle_mount(&mut self, want: Option<bool>) {
        let Some(block) = self.current_block().cloned() else {
            self.notice = Some((t!("deny_select_mountable").into_owned(), false));
            return;
        };
        if block.has_filesystem {
            let mounted = !block.mounts.is_empty();
            match (want, mounted) {
                (Some(true) | None, false) => match safety::check_mount(&block) {
                    Ok(()) => {
                        self.send(Action::Mount {
                            block: block.object_path,
                        });
                    }
                    Err(denial) => self.deny(block.short_name(), denial),
                },
                (Some(false) | None, true) => match safety::check_unmount(&block) {
                    Ok(()) => {
                        self.send(Action::Unmount {
                            block: block.object_path,
                        });
                    }
                    Err(denial) => self.deny(block.short_name(), denial),
                },
                _ => {}
            }
        } else if block.has_swap {
            match (want, block.swap_active) {
                (Some(true) | None, false) => {
                    self.send(Action::SwapStart {
                        block: block.object_path,
                    });
                }
                (Some(false) | None, true) => {
                    self.send(Action::SwapStop {
                        block: block.object_path,
                    });
                }
                _ => {}
            }
        } else {
            self.notice = Some((t!("deny_select_mountable").into_owned(), false));
        }
    }

    pub(super) fn toggle_luks(&mut self) {
        let (Some(snapshot), Some(block)) = (self.snapshot.as_ref(), self.current_block().cloned())
        else {
            return;
        };
        // If cursor is on the unlocked cleartext volume, operate on its LUKS backing block.
        let target = if block.is_encrypted {
            block
        } else if let Some(back) = &block.crypto_backing
            && let Some(enc) = snapshot.block(back)
        {
            enc.clone()
        } else {
            self.notice = Some((t!("deny_select_luks").into_owned(), false));
            return;
        };
        if target.cleartext.is_some() {
            match safety::check_lock(snapshot, &target) {
                Ok(()) => {
                    self.send(Action::Lock {
                        block: target.object_path,
                    });
                }
                Err(denial) => self.deny(target.short_name(), denial),
            }
        } else {
            let short = target.short_name();
            let form = SecretForm::new(
                t!("unlock_title", name = short),
                Some(t!("unlock_message", name = short).into_owned()),
                vec![t!("field_passphrase").into_owned()],
            );
            self.modal = Some(Modal::Secret {
                purpose: SecretPurpose::Unlock {
                    block_path: target.object_path,
                },
                form,
            });
        }
    }

    pub(super) fn power_off_drive(&mut self) {
        let (Some(snapshot), Some(drive)) = (self.snapshot.as_ref(), self.current_drive().cloned())
        else {
            self.notice = Some((t!("deny_select_drive").into_owned(), false));
            return;
        };
        match safety::check_power_off(snapshot, &drive) {
            Ok(()) => {
                self.send(Action::PowerOff {
                    drive: drive.object_path,
                });
            }
            Err(denial) => {
                let label = if drive.model.is_empty() {
                    "drive"
                } else {
                    &drive.model
                };
                self.deny(label, denial);
            }
        }
    }

    pub(super) fn refresh_smart(&mut self) {
        let Some(drive) = self.current_drive().cloned() else {
            self.notice = Some((t!("deny_select_drive").into_owned(), false));
            return;
        };
        self.send(Action::SmartRefresh {
            drive: drive.object_path,
        });
    }

    pub(super) fn open_delete_partition(&mut self) {
        let (Some(snapshot), Some(part)) = (self.snapshot.as_ref(), self.current_block().cloned())
        else {
            return;
        };
        if let Err(denial) = safety::check_delete_partition(snapshot, &part) {
            self.deny(part.short_name(), denial);
            return;
        }
        let short = part.short_name().to_owned();
        let guard = TargetGuard::of(&part);
        let form = LineForm::new(
            t!("confirm_delete_title", name = short),
            t!("confirm_delete_prompt", name = short, dev = part.device),
        );
        self.modal = Some(Modal::ConfirmName {
            expected: short,
            action: Action::DeletePartition {
                partition: part.object_path,
                guard,
            },
            form,
        });
    }

    pub(super) fn modal_key(&mut self, code: KeyCode) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            Modal::Option { kind, mut form } => self.option_key(kind, &mut form, code),
            Modal::Secret { purpose, mut form } => match form.handle_key(code) {
                SecretOutcome::Open => {
                    self.modal = Some(Modal::Secret { purpose, form });
                }
                SecretOutcome::Cancelled => {}
                SecretOutcome::Submit(secrets) => self.submit_secret(purpose, secrets),
            },
            Modal::ConfirmName {
                expected,
                action,
                mut form,
            } => match form.handle_key(code) {
                LineOutcome::Open => {
                    self.modal = Some(Modal::ConfirmName {
                        expected,
                        action,
                        form,
                    });
                }
                LineOutcome::Cancelled => {}
                LineOutcome::Submit(typed) => {
                    if typed.trim() == expected {
                        self.send(action);
                    } else {
                        self.notice = Some((t!("confirm_not_typed").into_owned(), false));
                    }
                }
            },
        }
    }

    fn submit_secret(&mut self, purpose: SecretPurpose, mut secrets: Vec<Typed>) {
        match purpose {
            SecretPurpose::Unlock { block_path } => {
                if let Some(passphrase) = secrets.pop() {
                    self.send(Action::Unlock {
                        block: block_path,
                        passphrase,
                    });
                }
            }
            SecretPurpose::NewPartition {
                disk_path,
                offset,
                size,
                fs,
                label,
            } => {
                if secrets.len() == 2 && secrets[0] == secrets[1] {
                    let passphrase = secrets.pop();
                    self.send(Action::CreatePartition {
                        disk: disk_path,
                        offset,
                        size,
                        fs,
                        label,
                        passphrase,
                    });
                } else {
                    self.notice = Some((t!("passphrase_mismatch").into_owned(), false));
                }
            }
            SecretPurpose::FormatEncrypted {
                block_path,
                short_name,
                fs,
                label,
                guard,
            } => {
                if secrets.len() == 2 && secrets[0] == secrets[1] {
                    let passphrase = secrets.pop();
                    let form = LineForm::new(
                        t!("confirm_format_title", name = short_name),
                        t!(
                            "confirm_format_prompt",
                            name = short_name,
                            dev = guard.device,
                            fs = format!("{} + LUKS2", fs.udisks_name())
                        ),
                    );
                    self.modal = Some(Modal::ConfirmName {
                        expected: short_name,
                        action: Action::Format {
                            block: block_path,
                            fs,
                            label,
                            passphrase,
                            guard,
                        },
                        form,
                    });
                } else {
                    self.notice = Some((t!("passphrase_mismatch").into_owned(), false));
                }
            }
        }
    }
}
