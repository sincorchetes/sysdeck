//! Flattening the drive/block/partition/LUKS/gap tree into navigable rows and dispatching keys.

use crossterm::event::KeyCode;

use super::DisksPanel;
use crate::model::{Block, Drive, Gap, Snapshot};

const PAGE: isize = 10;
const MAX_TREE_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Drive(String),
    Block(String),
    Gap(String, u64),
}

#[derive(Debug, Clone)]
pub enum Row<'a> {
    Drive(&'a Drive),
    Block { block: &'a Block, depth: usize },
    Gap { gap: Gap, depth: usize },
}

impl Row<'_> {
    pub fn key(&self) -> Key {
        match self {
            Row::Drive(d) => Key::Drive(d.object_path.clone()),
            Row::Block { block, .. } => Key::Block(block.object_path.clone()),
            Row::Gap { gap, .. } => Key::Gap(gap.disk_path.clone(), gap.offset),
        }
    }
}

pub fn rows(snapshot: &Snapshot) -> Vec<Row<'_>> {
    let mut out = Vec::new();
    for drive in &snapshot.drives {
        out.push(Row::Drive(drive));
        for block in snapshot.blocks.iter().filter(|b| {
            b.drive.as_deref() == Some(drive.object_path.as_str())
                && b.partition.is_none()
                && b.crypto_backing.is_none()
        }) {
            push_block_tree(&mut out, snapshot, block, 1);
        }
    }
    // Standalone blocks without a `Drive` object (e.g. attached loop images or virtual volumes).
    for block in snapshot.blocks.iter().filter(|b| {
        (b.drive.is_none()
            || b.drive
                .as_deref()
                .is_some_and(|d| snapshot.drive(d).is_none()))
            && b.partition.is_none()
            && b.crypto_backing.is_none()
    }) {
        push_block_tree(&mut out, snapshot, block, 0);
    }
    out
}

enum Child<'a> {
    Part(&'a Block),
    Free(Gap),
}

impl Child<'_> {
    fn offset(&self) -> u64 {
        match self {
            Child::Part(b) => b.partition.as_ref().map_or(0, |p| p.offset),
            Child::Free(g) => g.offset,
        }
    }
}

fn push_block_tree<'a>(
    out: &mut Vec<Row<'a>>,
    snapshot: &'a Snapshot,
    block: &'a Block,
    depth: usize,
) {
    out.push(Row::Block { block, depth });
    if depth >= MAX_TREE_DEPTH {
        return;
    }
    if let Some(clear_path) = &block.cleartext
        && let Some(clear) = snapshot.block(clear_path)
    {
        out.push(Row::Block {
            block: clear,
            depth: depth + 1,
        });
    }
    let mut children: Vec<Child<'a>> = snapshot
        .partitions_of(&block.object_path)
        .into_iter()
        .map(Child::Part)
        .chain(snapshot.gaps_of(block).into_iter().map(Child::Free))
        .collect();
    children.sort_by_key(Child::offset);
    for child in children {
        match child {
            Child::Part(part) => push_block_tree(out, snapshot, part, depth + 1),
            Child::Free(gap) => out.push(Row::Gap {
                gap,
                depth: depth + 1,
            }),
        }
    }
}

impl DisksPanel {
    pub(crate) fn rows(&self) -> Vec<Row<'_>> {
        self.snapshot.as_ref().map(rows).unwrap_or_default()
    }

    pub(crate) fn cursor(&self) -> usize {
        let rows = self.rows();
        self.selected
            .as_ref()
            .and_then(|key| rows.iter().position(|r| &r.key() == key))
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<Row<'_>> {
        self.rows().into_iter().nth(self.cursor())
    }

    pub(crate) fn current_block(&self) -> Option<&Block> {
        let snap = self.snapshot.as_ref()?;
        match self.current()? {
            Row::Block { block, .. } => snap.block(&block.object_path),
            _ => None,
        }
    }

    pub(crate) fn current_drive(&self) -> Option<&Drive> {
        let snap = self.snapshot.as_ref()?;
        match self.current()? {
            Row::Drive(d) => snap.drive(&d.object_path),
            Row::Block { block, .. } => snap.drive(block.drive.as_deref()?),
            Row::Gap { gap, .. } => snap.drive(snap.block(&gap.disk_path)?.drive.as_deref()?),
        }
    }

    pub(super) fn step(&mut self, by: isize) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor().saturating_add_signed(by).min(last);
        self.selected = rows.get(at).map(Row::key);
    }

    pub(super) fn press(&mut self, code: KeyCode) {
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step(1),
            KeyCode::Up | KeyCode::Char('k') => self.step(-1),
            KeyCode::PageDown => self.step(PAGE),
            KeyCode::PageUp => self.step(-PAGE),
            KeyCode::Home => self.step(isize::MIN / 2),
            KeyCode::End => self.step(isize::MAX / 2),
            KeyCode::Char('m') => self.toggle_mount(Some(true)),
            KeyCode::Char('u') => self.toggle_mount(Some(false)),
            KeyCode::Enter => self.activate_row(),
            KeyCode::Char('l') => self.toggle_luks(),
            KeyCode::Char('p') => self.power_off_drive(),
            KeyCode::Char('S') => self.refresh_smart(),
            KeyCode::Char('F') => self.open_format(),
            KeyCode::Char('t') => self.open_table(),
            KeyCode::Char('n') => self.open_new_partition(),
            KeyCode::Char('z') => self.open_resize(),
            KeyCode::Char('x') => self.open_delete_partition(),
            _ => {}
        }
    }
}
