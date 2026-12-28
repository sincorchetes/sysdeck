//! Started by systemd for one connection of `sysdeck-ufwd`: reads a request from standard
//! input, runs ufw and writes the answer to standard output.

// What can panic or wrap is refused when the program is built, not found when it runs (L11 of
// `docs/design/security-audit.md`). The tests may.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::io::{self, Read, Write};

use sysdeck_core::ufw::protocol::{MAX_REQUEST, Request, encode_reply};
use sysdeck_ufwd::runner::{SystemUfw, answer};

fn main() -> io::Result<()> {
    sysdeck_cli::plain_or_exit(
        "sysdeck-ufw-run",
        "Runs one request of sysdeck-ufwd, read from its input, and answers on its output.",
    );
    let mut line = String::new();
    io::stdin()
        .take(MAX_REQUEST as u64)
        .read_to_string(&mut line)?;
    let reply = match Request::decode(&line) {
        Some(request) => answer(&SystemUfw, &request),
        None => Err("not a request".to_owned()),
    };
    io::stdout().write_all(encode_reply(&reply).as_bytes())
}
