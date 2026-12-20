//! What a request says it is about: a logical volume (`vg=<name> lv=<name>`, as it always was) or a
//! ZFS dataset (`source=zfs:pool/dataset`) or a Btrfs subvolume (`source=btrfs:<uuid>/<path>`).
//! **One spelling for each**: `source=` carries only a dataset or a subvolume, so a volume cannot be
//! written two ways, and a line that has both forms, or half of
//! one, is not a request. There is no rule of precedence because there is nothing to choose
//! between: the line is refused.

use sysdeck_backup_snap::Source;

use crate::{
    error::WireError,
    fields::{self, Line},
};

/// The fields that say the source, in the place they have in the verb.
pub fn take(line: &mut Line<'_>) -> Result<Source, WireError> {
    if line.next_key() == Some("source") {
        return match Source::parse(line.take("source")?) {
            Ok(source @ (Source::Zfs(_) | Source::Btrfs { .. })) => Ok(source),
            _ => Err(WireError::Malformed(
                "source= is a ZFS dataset or a Btrfs subvolume",
            )),
        };
    }
    Ok(Source::lvm(
        &fields::name(line.take("vg")?)?,
        &fields::name(line.take("lv")?)?,
    ))
}

/// The fields as `take` reads them.
pub fn text(source: &Source) -> String {
    match source {
        Source::Lvm { vg, lv } => format!("vg={vg} lv={lv}"),
        Source::Zfs(_) | Source::Btrfs { .. } => format!("source={source}"),
    }
}
