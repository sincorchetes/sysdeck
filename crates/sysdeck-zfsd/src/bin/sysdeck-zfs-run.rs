//! Started by systemd for one connection of `sysdeck-zfsd`, in the unit of one class
//! (`sysdeck-zfs-run read`, `... key`): reads a request from standard input, runs `zpool` or
//! `zfs` if it is of that class, and writes the answer to standard output.

use std::{
    env,
    io::{self, Read, Write},
    process::ExitCode,
};

use sysdeck_core::zfs::{
    Class,
    protocol::{MAX_REQUEST, decode, encode_reply},
};
use sysdeck_zfsd::runner::{SystemZfs, answer};

fn main() -> io::Result<ExitCode> {
    let Some(class) = env::args().nth(1).as_deref().and_then(Class::parse) else {
        eprintln!("usage: sysdeck-zfs-run <read|dataset|pool|create|destroy|key>");
        return Ok(ExitCode::FAILURE);
    };
    let mut line = String::new();
    io::stdin()
        .take(MAX_REQUEST as u64)
        .read_to_string(&mut line)?;
    let reply = match decode(&line) {
        Some(request) => answer(&SystemZfs, &request, class),
        None => Err("not a request".to_owned()),
    };
    io::stdout().write_all(encode_reply(&reply).as_bytes())?;
    Ok(ExitCode::SUCCESS)
}
