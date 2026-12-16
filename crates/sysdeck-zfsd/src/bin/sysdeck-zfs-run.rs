//! Started by systemd for one connection of `sysdeck-zfsd`: reads a request from standard
//! input, runs `zpool` or `zfs` and writes the answer to standard output.

use std::io::{self, Read, Write};

use sysdeck_core::zfs::protocol::{MAX_REQUEST, decode, encode_reply};
use sysdeck_zfsd::runner::{SystemZfs, answer};

fn main() -> io::Result<()> {
    let mut line = String::new();
    io::stdin()
        .take(MAX_REQUEST as u64)
        .read_to_string(&mut line)?;
    let reply = match decode(&line) {
        Some(request) => answer(&SystemZfs, &request),
        None => Err("not a request".to_owned()),
    };
    io::stdout().write_all(encode_reply(&reply).as_bytes())
}
