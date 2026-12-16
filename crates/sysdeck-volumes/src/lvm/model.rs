//! What the panel knows about volume groups and logical volumes.

use crate::blocks::Blocks;

/// Most groups listed, and most devices and volumes of one.
pub const MAX_GROUPS: usize = 32;
pub const MAX_ITEMS: usize = 128;

/// A device of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pv {
    pub block: String,
    pub device: String,
    pub size: u64,
    /// How much no volume uses.
    pub free: u64,
}

impl Pv {
    pub fn used(&self) -> u64 {
        self.size.saturating_sub(self.free)
    }
}

/// A volume of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lv {
    pub path: String,
    pub name: String,
    pub uuid: String,
    pub size: u64,
    pub active: bool,
    /// `block` for a plain volume; `pool`, `thin`... for the others, which are only shown.
    pub kind: String,
    /// The block device of the volume while it is active.
    pub face: Option<String>,
    pub device: String,
}

impl Lv {
    /// Whether this is a plain volume, the only kind that is changed here.
    pub fn is_plain(&self) -> bool {
        self.kind == "block"
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vg {
    pub path: String,
    pub name: String,
    pub uuid: String,
    pub size: u64,
    pub free: u64,
    /// How many of its devices are missing.
    pub missing: u32,
    pub devices: Vec<Pv>,
    pub volumes: Vec<Lv>,
}

/// A line of the list: a group, one of its volumes or one of its devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    Group(usize),
    Volume(usize, usize),
    Device(usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    pub groups: Vec<Vg>,
    pub blocks: Blocks,
}

impl Snapshot {
    pub fn group(&self, path: &str) -> Option<&Vg> {
        self.groups.iter().find(|group| group.path == path)
    }

    pub fn volume(&self, path: &str) -> Option<(&Vg, &Lv)> {
        self.groups
            .iter()
            .find_map(|g| g.volumes.iter().find(|v| v.path == path).map(|v| (g, v)))
    }

    /// The lines of the list, in the order they are drawn: each group, its volumes and then
    /// its devices.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(g));
            rows.extend((0..group.volumes.len()).map(|v| Row::Volume(g, v)));
            rows.extend((0..group.devices.len()).map(|d| Row::Device(g, d)));
        }
        rows
    }

    /// What a line is called, to find it again after a new reading.
    pub fn key(&self, row: Row) -> Option<String> {
        match row {
            Row::Group(g) => Some(self.groups.get(g)?.path.clone()),
            Row::Volume(g, v) => Some(self.groups.get(g)?.volumes.get(v)?.path.clone()),
            Row::Device(g, d) => Some(self.groups.get(g)?.devices.get(d)?.block.clone()),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
