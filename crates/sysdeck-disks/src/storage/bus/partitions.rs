//! Making and resizing partitions: the two things that take more than one call to UDisks.

use super::*;
use crate::model::FsKind;

impl Bus {
    /// Writes a new file system on `block`, wiping what was there.
    pub(super) async fn format_block(
        &self,
        block: &str,
        fs: FsKind,
        label: &str,
        passphrase: Option<&str>,
    ) -> Result<(), Trouble> {
        let opts = format_options(fs, label, passphrase);
        udisks_call!(
            self,
            block,
            IF_BLOCK,
            "Format",
            (),
            &(fs.udisks_name(), &opts)
        )
    }

    /// Makes a partition of `(offset, size)` in the free space of `disk`, with a file system.
    pub(super) async fn create_partition(
        &self,
        disk: &str,
        (offset, size): (u64, u64),
        fs: FsKind,
        label: &str,
        passphrase: Option<&str>,
    ) -> Result<(), Trouble> {
        let empty = Options::new();
        let fmt_opts = format_options(fs, label, passphrase);
        udisks_call!(
            self,
            disk,
            IF_TABLE,
            "CreatePartitionAndFormat",
            OwnedObjectPath,
            &(offset, size, "", label, &empty, fs.udisks_name(), &fmt_opts,)
        )
    }

    /// Resizes a partition, and the file system in it if it has one, in the order that never
    /// leaves the file system larger than the partition: the file system first when it
    /// shrinks, the partition first when it grows.
    pub(super) async fn resize_partition(
        &self,
        partition: &str,
        (current_size, new_size): (u64, u64),
        has_filesystem: bool,
    ) -> Result<(), Trouble> {
        let empty = Options::new();
        if new_size < current_size {
            if has_filesystem {
                udisks_call!(self, partition, IF_FS, "Resize", (), &(new_size, &empty))?;
            }
            udisks_call!(self, partition, IF_PART, "Resize", (), &(new_size, &empty))
        } else {
            udisks_call!(self, partition, IF_PART, "Resize", (), &(new_size, &empty))?;
            if has_filesystem {
                udisks_call!(self, partition, IF_FS, "Resize", (), &(0_u64, &empty))?;
            }
            Ok(())
        }
    }
}
