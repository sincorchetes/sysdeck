//! What the export of the panel does: takes every entry of the open keyring, makes a KDBX file of
//! them protected by a password that the user chose, and writes it where the user said, **never
//! over a file that is there** and for the user alone (`0600`). The file is made in memory that
//! is wiped, and what is written is only what is protected.

use std::{fs::OpenOptions, io::Write, os::unix::fs::OpenOptionsExt};

use sysdeck_export::{Cost, Record};

use crate::import::path_of;

/// Makes the file and writes it; gives how many entries are in it.
pub fn write(typed: &str, records: &[Record], password: &str, cost: Cost) -> Result<usize, String> {
    let path = path_of(typed)?;
    let bytes = sysdeck_export::kdbx(records, password, cost).map_err(|e| e.to_string())?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => "there is a file there already".to_owned(),
            _ => e.to_string(),
        })?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    if let Err(error) = written {
        // A file that is half written is of no use to anybody: it goes.
        let _ = std::fs::remove_file(&path);
        return Err(error.to_string());
    }
    Ok(records.iter().filter(|r| r.kind != "network").count())
}

#[cfg(test)]
mod tests;
