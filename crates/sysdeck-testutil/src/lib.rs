//! Shared helpers for integration tests.

use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

use zbus::{Connection, connection::Builder};

mod locale;
mod polkit;

pub use locale::{assert_same_keys, locale_keys};
pub use polkit::{Asked, FakePolkit, serve_polkit};

const CAP_NET_ADMIN: u32 = 12;

/// Whether this process holds `CAP_NET_ADMIN` (bit 12 of `CapEff` in /proc).
/// The kernel only serves nftables dumps to processes that do.
pub fn has_cap_net_admin() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").expect("read /proc/self/status");
    let cap_eff = status
        .lines()
        .find_map(|l| l.strip_prefix("CapEff:"))
        .expect("CapEff line");
    let mask = u64::from_str_radix(cap_eff.trim(), 16).expect("hex capability mask");
    mask & (1 << CAP_NET_ADMIN) != 0
}

/// A throwaway `dbus-daemon`, one per test, so tests never share a bus
/// (and never touch the real session bus). Killed on drop.
///
/// Panics when `dbus-daemon` is missing: integration tests are mandatory and
/// must not pass without running. It is part of the devenv shell.
pub struct PrivateBus {
    child: Child,
    address: String,
}

impl PrivateBus {
    pub fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be on PATH (it is part of the devenv shell)");
        let mut address = String::new();
        BufReader::new(child.stdout.take().expect("piped stdout"))
            .read_line(&mut address)
            .expect("dbus-daemon prints its address");
        let address = address.trim().to_owned();
        assert!(!address.is_empty(), "dbus-daemon did not print an address");
        Self { child, address }
    }

    /// A builder for a connection to this bus.
    pub fn builder(&self) -> Builder<'static> {
        Builder::address(self.address.as_str())
    }

    /// A plain client connection to this bus.
    pub async fn connect(&self) -> Connection {
        self.builder()
            .build()
            .await
            .expect("connect to private bus")
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
