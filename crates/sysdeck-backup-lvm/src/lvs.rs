//! The rows of `lvs`, asked with a separator and no header, so that no JSON is needed. LVM names
//! cannot contain the separator; a row whose fields do not fit the types is skipped.

use sysdeck_backup_snap::{LvUuid, LvmName, Tenths};

use crate::exec::MAX_OUTPUT;

/// The columns, in this order, for `lvs -o`.
pub const COLUMNS: &str = "vg_name,lv_name,lv_uuid,lv_size,lv_attr,origin,pool_lv,snap_percent,data_percent,metadata_percent,lv_tags";
pub const SEPARATOR: &str = "|";
const FIELDS: usize = 11;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub vg: LvmName,
    pub lv: LvmName,
    pub uuid: LvUuid,
    pub bytes: u64,
    pub attr: String,
    pub origin: Option<LvmName>,
    pub pool: Option<LvmName>,
    pub snap_percent: Option<Tenths>,
    pub data_percent: Option<Tenths>,
    pub meta_percent: Option<Tenths>,
    pub tags: Vec<String>,
}

impl Row {
    pub fn tagged(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// The fifth attribute character: `I` is a snapshot that LVM dropped.
    pub fn invalid(&self) -> bool {
        self.attr.chars().nth(4) == Some('I')
    }
}

/// At most `limit` rows are kept; the rest of the lines are ignored.
pub fn parse_rows(text: &str, limit: usize) -> Vec<Row> {
    text.lines()
        .take(MAX_OUTPUT as usize / 64)
        .filter_map(parse_row)
        .take(limit)
        .collect()
}

fn parse_row(line: &str) -> Option<Row> {
    let fields: Vec<&str> = line.trim().split(SEPARATOR).map(str::trim).collect();
    let [
        vg,
        lv,
        uuid,
        bytes,
        attr,
        origin,
        pool,
        snap,
        data,
        meta,
        tags,
    ] = <[&str; FIELDS]>::try_from(fields).ok()?;
    Some(Row {
        vg: LvmName::new(vg).ok()?,
        lv: LvmName::new(lv).ok()?,
        uuid: LvUuid::new(uuid).ok()?,
        bytes: bytes.parse().ok()?,
        attr: attr.to_owned(),
        origin: optional_name(origin)?,
        pool: optional_name(pool)?,
        snap_percent: percent(snap)?,
        data_percent: percent(data)?,
        meta_percent: percent(meta)?,
        tags: tags
            .split(',')
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect(),
    })
}

/// Empty is "no such number"; a number that is not 0 to 100 makes the row bad.
fn percent(text: &str) -> Option<Option<Tenths>> {
    if text.is_empty() {
        return Some(None);
    }
    tenths(text).map(Some)
}

/// `"45.35"` is 453 tenths of a percent: a number from 0 to 100, no more than a few digits.
pub fn tenths(text: &str) -> Option<Tenths> {
    if text.len() > 12 || !text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    if !(0.0..=100.0).contains(&value) {
        return None;
    }
    Tenths::new((value * 10.0).round() as u16)
}

/// Empty is "no name"; a name that is not one makes the row bad.
fn optional_name(text: &str) -> Option<Option<LvmName>> {
    if text.is_empty() {
        return Some(None);
    }
    LvmName::new(text).ok().map(Some)
}
