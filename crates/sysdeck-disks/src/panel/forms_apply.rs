//! Validating, confirming and applying `OptionForm` modals of the Disks panel.

use crossterm::event::KeyCode;
use rust_i18n::t;
use sysdeck_panel::{LineForm, OptionForm, OptionOutcome, SecretForm, human_bytes};

use super::{DisksPanel, FormKind, Modal, SecretPurpose};
use crate::{
    model::{FsKind, TableKind},
    safety::{self, parse_size_bytes, valid_label},
    storage::{Action, TargetGuard},
};

impl DisksPanel {
    pub(super) fn option_key(&mut self, kind: FormKind, form: &mut OptionForm, code: KeyCode) {
        match form.handle_key(code) {
            OptionOutcome::Open => {
                self.modal = Some(Modal::Option {
                    kind,
                    form: std::mem::replace(form, OptionForm::new("", Vec::new())),
                });
            }
            OptionOutcome::Cancelled => {}
            OptionOutcome::Review => {
                self.review_option(&kind, form);
                self.modal = Some(Modal::Option {
                    kind,
                    form: std::mem::replace(form, OptionForm::new("", Vec::new())),
                });
            }
            OptionOutcome::Apply => self.apply_option(kind, form),
        }
    }

    fn review_option(&self, kind: &FormKind, form: &mut OptionForm) {
        match kind {
            FormKind::Format { short_name, .. } => {
                let fs = FsKind::ALL[form.chosen(0)];
                let label = form.typed(1).trim();
                if !valid_label(fs, label) {
                    form.refuse(1, t!("label_invalid", fs = fs.udisks_name()));
                } else {
                    form.ask(t!(
                        "format_question",
                        name = short_name,
                        fs = fs.udisks_name()
                    ));
                }
            }
            FormKind::Table { short_name, .. } => {
                form.ask(t!("table_question", name = short_name));
            }
            FormKind::Partition {
                disk_path,
                disk_short,
                offset,
                max_size,
            } => {
                let Some(bytes) = parse_size_bytes(form.typed(0), *max_size) else {
                    form.refuse(0, t!("size_invalid", max = human_bytes(*max_size)));
                    return;
                };
                if let Some(snap) = &self.snapshot
                    && safety::check_create_partition(snap, disk_path, *offset, bytes).is_err()
                {
                    form.refuse(0, t!("deny_mbr_limit"));
                    return;
                }
                let fs = FsKind::ALL[form.chosen(1)];
                let label = form.typed(2).trim();
                if !valid_label(fs, label) {
                    form.refuse(2, t!("label_invalid", fs = fs.udisks_name()));
                } else {
                    form.ask(t!(
                        "part_question",
                        size = human_bytes(bytes),
                        fs = fs.udisks_name(),
                        name = disk_short
                    ));
                }
            }
            FormKind::Resize {
                part_path,
                short_name,
                max_size,
                ..
            } => {
                let Some(bytes) = parse_size_bytes(form.typed(0), *max_size) else {
                    form.refuse(0, t!("size_invalid", max = human_bytes(*max_size)));
                    return;
                };
                if let Some(snap) = &self.snapshot
                    && let Some(part) = snap.block(part_path)
                    && let Err(denial) = safety::check_resize(snap, part, Some(bytes))
                {
                    let reason = match denial {
                        safety::Denial::CannotShrinkXfs => t!("deny_shrink_xfs"),
                        _ => t!("deny_not_resizable", name = short_name),
                    };
                    form.refuse(0, reason);
                    return;
                }
                form.ask(t!(
                    "resize_question",
                    name = short_name,
                    size = human_bytes(bytes)
                ));
            }
        }
    }

    fn apply_option(&mut self, kind: FormKind, form: &OptionForm) {
        match kind {
            FormKind::Format {
                block_path,
                short_name,
                guard,
            } => self.apply_format(block_path, short_name, guard, form),
            FormKind::Table {
                disk_path,
                short_name,
                guard,
            } => self.apply_table(disk_path, short_name, guard, form),
            FormKind::Partition {
                disk_path,
                disk_short,
                offset,
                max_size,
            } => self.apply_partition(disk_path, disk_short, (offset, max_size), form),
            FormKind::Resize {
                part_path,
                current_size,
                max_size,
                has_filesystem,
                guard,
                ..
            } => self.apply_resize(
                part_path,
                (current_size, max_size),
                has_filesystem,
                guard,
                form,
            ),
        }
    }

    fn apply_format(
        &mut self,
        block_path: String,
        short_name: String,
        guard: TargetGuard,
        form: &OptionForm,
    ) {
        let fs = FsKind::ALL[form.chosen(0)];
        let label = form.typed(1).trim().to_owned();
        if !valid_label(fs, &label) {
            return;
        }
        if form.toggled(2) {
            self.modal = Some(Modal::Secret {
                purpose: SecretPurpose::FormatEncrypted {
                    block_path,
                    short_name: short_name.clone(),
                    fs,
                    label,
                    guard,
                },
                form: double_secret_form(&short_name),
            });
        } else {
            let confirm = LineForm::new(
                t!("confirm_format_title", name = short_name),
                t!(
                    "confirm_format_prompt",
                    name = short_name,
                    dev = guard.device,
                    fs = fs.udisks_name()
                ),
            );
            self.modal = Some(Modal::ConfirmName {
                expected: short_name,
                action: Action::Format {
                    block: block_path,
                    fs,
                    label,
                    passphrase: None,
                    guard,
                },
                form: confirm,
            });
        }
    }

    fn apply_table(
        &mut self,
        disk_path: String,
        short_name: String,
        guard: TargetGuard,
        form: &OptionForm,
    ) {
        let table = TableKind::ALL[form.chosen(0)];
        let confirm = LineForm::new(
            t!("confirm_table_title", name = short_name),
            t!(
                "confirm_table_prompt",
                name = short_name,
                dev = guard.device,
                kind = table.label()
            ),
        );
        self.modal = Some(Modal::ConfirmName {
            expected: short_name,
            action: Action::CreateTable {
                disk: disk_path,
                kind: table,
                guard,
            },
            form: confirm,
        });
    }

    fn apply_partition(
        &mut self,
        disk_path: String,
        disk_short: String,
        (offset, max_size): (u64, u64),
        form: &OptionForm,
    ) {
        let Some(size) = parse_size_bytes(form.typed(0), max_size) else {
            return;
        };
        let fs = FsKind::ALL[form.chosen(1)];
        let label = form.typed(2).trim().to_owned();
        if !valid_label(fs, &label) {
            return;
        }
        if form.toggled(3) {
            self.modal = Some(Modal::Secret {
                purpose: SecretPurpose::NewPartition {
                    disk_path,
                    offset,
                    size,
                    fs,
                    label,
                },
                form: double_secret_form(&disk_short),
            });
        } else {
            self.send(Action::CreatePartition {
                disk: disk_path,
                offset,
                size,
                fs,
                label,
                passphrase: None,
            });
        }
    }

    fn apply_resize(
        &mut self,
        part_path: String,
        (current_size, max_size): (u64, u64),
        has_filesystem: bool,
        guard: TargetGuard,
        form: &OptionForm,
    ) {
        let Some(new_size) = parse_size_bytes(form.typed(0), max_size) else {
            return;
        };
        if new_size != current_size {
            self.send(Action::ResizePartition {
                partition: part_path,
                current_size,
                new_size,
                has_filesystem,
                guard,
            });
        }
    }
}

fn double_secret_form(name: &str) -> SecretForm {
    SecretForm::new(
        t!("encrypt_title", name = name),
        Some(t!("encrypt_message").into_owned()),
        vec![
            t!("field_passphrase").into_owned(),
            t!("field_confirm_passphrase").into_owned(),
        ],
    )
}
