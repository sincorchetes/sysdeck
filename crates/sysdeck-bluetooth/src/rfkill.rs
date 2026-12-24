//! The block of the Bluetooth radio by software, lifted through `/dev/rfkill`: the kernel takes
//! one event of 8 bytes there, the same that `rfkill unblock bluetooth` writes. The session user
//! may write it (logind gives the seat the file with `uaccess`).

use std::{
    fs::OpenOptions,
    io::{self, Write},
    path::Path,
};

/// `RFKILL_TYPE_BLUETOOTH` of `linux/rfkill.h`.
const BLUETOOTH: u8 = 2;
/// `RFKILL_OP_CHANGE_ALL`: every radio of the type, not the one of an index.
const CHANGE_ALL: u8 = 3;

/// `struct rfkill_event`: index (u32, unused with `CHANGE_ALL`), type, operation, soft, hard.
fn event(blocked: bool) -> [u8; 8] {
    [0, 0, 0, 0, BLUETOOTH, CHANGE_ALL, u8::from(blocked), 0]
}

/// Blocks or unblocks, by software, every Bluetooth radio. A block by hardware (a switch of the
/// machine) is not touched: the kernel keeps it.
pub fn set_blocked(path: &Path, blocked: bool) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .open(path)?
        .write_all(&event(blocked))
}

#[cfg(test)]
mod tests;
