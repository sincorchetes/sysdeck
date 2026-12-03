//! Shared helpers for integration tests.

use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use zbus::{Connection, connection::Builder};

mod locale;
mod packagekit;
mod polkit;

pub use locale::{assert_same_keys, locale_keys};
pub use packagekit::RealPackageKit;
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

/// The configuration of the throwaway bus: like a session bus, but with no folder of
/// services to start. A name nobody serves on it is just missing, so a test never starts the
/// real obexd, portal or anything else that is installed on the machine.
const CONFIG: &str = r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#;

/// A throwaway `dbus-daemon`, one per test, so tests never share a bus
/// (and never touch the real session bus). Killed on drop.
///
/// Panics when `dbus-daemon` is missing: integration tests are mandatory and
/// must not pass without running. It is part of the devenv shell.
pub struct PrivateBus {
    child: Child,
    address: String,
    config: PathBuf,
}

impl PrivateBus {
    pub fn start() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let config = std::env::temp_dir().join(format!(
            "sysdeck-bus-{}-{}.conf",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&config, CONFIG).expect("write the configuration of the private bus");
        let mut child = Command::new("dbus-daemon")
            .arg("--nofork")
            .arg("--print-address")
            .arg(format!("--config-file={}", config.display()))
            .stdout(Stdio::piped())
            .spawn()
            .expect("dbus-daemon must be on PATH (it is part of the devenv shell)");
        let mut address = String::new();
        BufReader::new(child.stdout.take().expect("piped stdout"))
            .read_line(&mut address)
            .expect("dbus-daemon prints its address");
        let address = address.trim().to_owned();
        assert!(!address.is_empty(), "dbus-daemon did not print an address");
        Self {
            child,
            address,
            config,
        }
    }

    /// The address of the bus, for what has to be started with it (a daemon of the system).
    pub fn address(&self) -> &str {
        &self.address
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
        let _ = std::fs::remove_file(&self.config);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real daemon, on a bus of our own: it answers, and it is the dummy backend.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_real_packagekit_starts_in_its_own_namespace_and_says_what_it_is() {
        let bus = PrivateBus::start();
        let Some(_daemon) = RealPackageKit::start(&bus).await else {
            return;
        };
        let connection = bus.connect().await;
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.PackageKit",
            "/org/freedesktop/PackageKit",
            "org.freedesktop.PackageKit",
        )
        .await
        .unwrap();
        let backend: String = proxy.get_property("BackendName").await.unwrap();
        assert_eq!(backend, "dummy");
    }
}
