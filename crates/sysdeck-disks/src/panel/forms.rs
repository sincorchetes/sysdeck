//! Opening `OptionForm` modals for formatting, creating a partition table, creating a partition in
//! free space, and resizing a partition. Review and submission live in [`super::forms_apply`].

use rust_i18n::t;
use sysdeck_panel::{OptionForm, OptionRow, human_bytes};

use super::{DisksPanel, FormKind, Modal, Row};
use crate::{
    model::{FsKind, MAX_LABEL, TableKind},
    safety,
    storage::TargetGuard,
};

fn label_char(c: char) -> bool {
    !c.is_control() && !matches!(c, '/' | '\\' | ':' | '"' | '*' | '?' | '<' | '>' | '|')
}

fn size_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == ' '
}

fn fs_choices() -> Vec<String> {
    FsKind::ALL
        .iter()
        .map(|k| k.udisks_name().to_owned())
        .collect()
}

fn table_choices() -> Vec<String> {
    TableKind::ALL
        .iter()
        .map(|k| k.label().to_owned())
        .collect()
}

impl DisksPanel {
    pub(super) fn open_format(&mut self) {
        let (Some(snapshot), Some(block)) = (self.snapshot.as_ref(), self.current_block().cloned())
        else {
            return;
        };
        if let Err(denial) = safety::check_format(snapshot, &block) {
            self.deny(block.short_name(), denial);
            return;
        }
        let short = block.short_name().to_owned();
        let guard = TargetGuard::of(&block);
        let rows = vec![
            OptionRow::choice(t!("row_fs"), fs_choices(), 0),
            OptionRow::text(t!("row_label"), "", label_char, MAX_LABEL, t!("row_empty")),
            OptionRow::toggle(t!("row_encrypt"), false),
        ];
        let form =
            OptionForm::new(t!("format_title", name = short), rows).with_hint(t!("format_hint"));
        self.modal = Some(Modal::Option {
            kind: FormKind::Format {
                block_path: block.object_path,
                short_name: short,
                guard,
            },
            form,
        });
    }

    pub(super) fn open_table(&mut self) {
        let (Some(snapshot), Some(disk)) = (self.snapshot.as_ref(), self.current_block().cloned())
        else {
            return;
        };
        if let Err(denial) = safety::check_new_table(snapshot, &disk) {
            self.deny(disk.short_name(), denial);
            return;
        }
        let short = disk.short_name().to_owned();
        let guard = TargetGuard::of(&disk);
        let rows = vec![OptionRow::choice(t!("row_table_kind"), table_choices(), 0)];
        let form =
            OptionForm::new(t!("table_title", name = short), rows).with_hint(t!("format_hint"));
        self.modal = Some(Modal::Option {
            kind: FormKind::Table {
                disk_path: disk.object_path,
                short_name: short,
                guard,
            },
            form,
        });
    }

    pub(super) fn open_new_partition(&mut self) {
        let (Some(snapshot), Some(Row::Gap { gap, .. })) = (self.snapshot.as_ref(), self.current())
        else {
            self.notice = Some((t!("deny_select_gap").into_owned(), false));
            return;
        };
        let disk_short = gap
            .disk_device
            .rsplit('/')
            .next()
            .unwrap_or(&gap.disk_device)
            .to_owned();
        if let Err(denial) =
            safety::check_create_partition(snapshot, &gap.disk_path, gap.offset, gap.size)
        {
            self.deny(&disk_short, denial);
            return;
        }
        let max_h = human_bytes(gap.size);
        let rows = vec![
            OptionRow::text(t!("row_size", max = max_h), "max", size_char, 16, "max"),
            OptionRow::choice(t!("row_fs"), fs_choices(), 0),
            OptionRow::text(t!("row_label"), "", label_char, MAX_LABEL, t!("row_empty")),
            OptionRow::toggle(t!("row_encrypt"), false),
        ];
        let form =
            OptionForm::new(t!("part_title", name = disk_short), rows).with_hint(t!("part_hint"));
        self.modal = Some(Modal::Option {
            kind: FormKind::Partition {
                disk_path: gap.disk_path,
                disk_short,
                offset: gap.offset,
                max_size: gap.size,
            },
            form,
        });
    }

    pub(super) fn open_resize(&mut self) {
        let (Some(snapshot), Some(part)) = (self.snapshot.as_ref(), self.current_block().cloned())
        else {
            return;
        };
        if let Err(denial) = safety::check_resize(snapshot, &part, None) {
            self.deny(part.short_name(), denial);
            return;
        }
        let max_size = snapshot.max_resize_of(&part);
        let max_h = human_bytes(max_size);
        let short = part.short_name().to_owned();
        let guard = TargetGuard::of(&part);
        let rows = vec![OptionRow::text(
            t!("row_size", max = max_h),
            "max",
            size_char,
            16,
            "max",
        )];
        let form =
            OptionForm::new(t!("resize_title", name = short), rows).with_hint(t!("part_hint"));
        self.modal = Some(Modal::Option {
            kind: FormKind::Resize {
                part_path: part.object_path,
                short_name: short,
                current_size: part.size,
                max_size,
                has_filesystem: part.has_filesystem,
                guard,
            },
            form,
        });
    }
}
