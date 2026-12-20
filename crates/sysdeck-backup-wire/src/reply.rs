//! The replies. `ERR <kind>` is the whole of a failure: no text of a program goes through. A good
//! reply is `OK` with fields, and a list is `OK count=N` followed by `N` lines of `SEEN`. Decoding
//! is as strict as for a request, and nothing is taken from a reply that was not asked for.

use sysdeck_backup_snap::{FsKind, Inspection, Layer, MAX_SEEN, RunnerError, Seen, SnapRef, Usage};

use crate::fields;

/// The longest row there is: `SEEN vg=<128> lv=<128> uuid=<38> tagged=1 mount=<255>` and its end of
/// line. A row is never longer than this, whatever the volume.
pub const MAX_ROW: usize = 584;

/// A reply is never longer than this: `OK count=4097` and the most rows a listing may have, each at
/// its longest. Exactly this long is valid; one byte more is not.
pub const MAX_REPLY: usize = "OK count=4097\n".len() + (MAX_SEEN + 1) * MAX_ROW;

/// What a call comes to: its value, or why the other side could not.
pub type Outcome<T> = Result<T, RunnerError>;

/// A mount point that is not a plain path, as `Seen` carries it: it is, by what it is, not where a
/// run of ours mounts.
const ODD_PATH: &str = "/?";

pub fn error(why: RunnerError) -> String {
    let kind = match why {
        RunnerError::Failed => "failed",
        RunnerError::Gone => "gone",
        RunnerError::Busy => "busy",
        RunnerError::TimedOut => "timedout",
    };
    format!("ERR {kind}\n")
}

pub fn unit() -> String {
    "OK\n".to_owned()
}

fn level(value: Option<sysdeck_backup_snap::Tenths>) -> String {
    value.map_or("-".to_owned(), |t| t.get().to_string())
}

pub fn inspection(found: &Inspection) -> String {
    let at = &found.at;
    let (data, meta) = (
        level(found.pool.map(|p| p.data)),
        level(found.pool.map(|p| p.meta)),
    );
    let (fs, layer) = (fs_name(found.fs), layer_name(found.layer));
    format!(
        "OK vg={} lv={} uuid={} bytes={} fs={fs} layer={layer} vg_free={} data={data} meta={meta}\n",
        at.vg, at.lv, at.uuid, found.bytes, found.vg_free
    )
}

pub fn snap(made: &SnapRef) -> String {
    format!("OK vg={} name={} uuid={}\n", made.vg, made.name, made.uuid)
}

pub fn usage(now: &Usage) -> String {
    match now {
        Usage::Classic { used, invalid } => {
            format!(
                "OK kind=classic used={} invalid={}\n",
                used.get(),
                u8::from(*invalid)
            )
        }
        Usage::Thin(pool) => format!(
            "OK kind=thin data={} meta={}\n",
            pool.data.get(),
            pool.meta.get()
        ),
    }
}

fn seen_line(item: &Seen) -> String {
    let mount = match &item.mounted_at {
        None => "-",
        Some(at) => fields::plain_text(at).unwrap_or(ODD_PATH_MARK),
    };
    format!(
        "SEEN vg={} lv={} uuid={} tagged={} mount={mount}\n",
        item.vg,
        item.lv,
        item.uuid,
        u8::from(item.tagged)
    )
}

/// How an odd path is written: it has no characters of its own to put in a line.
const ODD_PATH_MARK: &str = "~";

pub fn list(items: &[Seen]) -> String {
    let rows: String = items.iter().map(seen_line).collect();
    format!("OK count={}\n{rows}", items.len())
}

pub fn found(item: Option<&Seen>) -> String {
    match item {
        None => "OK found=0\n".to_owned(),
        Some(item) => format!("OK found=1\n{}", seen_line(item)),
    }
}

fn fs_name(fs: FsKind) -> &'static str {
    match fs {
        FsKind::Ext4 => "ext4",
        FsKind::Xfs => "xfs",
    }
}

fn layer_name(layer: Layer) -> &'static str {
    match layer {
        Layer::Classic => "classic",
        Layer::Thin => "thin",
    }
}

mod decode;

pub(crate) use decode::{Reply, open, without_body};
pub use decode::{
    decode_found, decode_inspection, decode_list, decode_snap, decode_unit, decode_usage,
};
