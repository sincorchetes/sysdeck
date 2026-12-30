//! Shared helpers for integration tests.

use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use zbus::{Connection, connection::Builder};

mod locale;
mod packagekit;
mod polkit;
mod script;
mod temp;
pub mod units;

pub use locale::{assert_same_keys, locale_keys};
pub use packagekit::RealPackageKit;
pub use polkit::{Asked, FakePolkit, serve_polkit, serve_polkit_with_details};
pub use script::write_executable;
pub use temp::TempDir;

const CAP_NET_ADMIN: u32 = 12;

/// Announces, from the connection of a fake service, that a property of `interface` changed on
/// the object at `path`, as the real one does all the time (the strength of an access point).
pub async fn announce_change(server: &Connection, path: &str, interface: &str) {
    let changed: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
    let body = (interface, changed, Vec::<&str>::new());
    server
        .emit_signal(
            None::<&str>,
            path,
            "org.freedesktop.DBus.Properties",
            "PropertiesChanged",
            &body,
        )
        .await
        .expect("announce a change");
}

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
/// `{folder}` is where its socket goes.
const CONFIG: &str = r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:dir={folder}</listen>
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
    /// Holds the configuration and the socket: the daemon is killed, so it cannot remove
    /// its socket itself.
    folder: PathBuf,
}

impl PrivateBus {
    pub fn start() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // In `/tmp` and not in `TMPDIR`: the path of a socket has to be short.
        let folder = PathBuf::from("/tmp").join(format!(
            "sysdeck-bus-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // What a test that was killed left under the same number.
        let _ = fs::remove_dir_all(&folder);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&folder)
            .expect("create the folder of the private bus");
        let config = folder.join("bus.conf");
        let listening = CONFIG.replace("{folder}", &folder.display().to_string());
        fs::write(&config, listening).expect("write the configuration of the private bus");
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
            folder,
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

    /// A connection to this bus. Its object server listens before it reads a message, as
    /// that of a service of ours does (`sysdeck-serving`): a fake that is given its objects
    /// afterwards answers the first call it is sent.
    pub async fn connect(&self) -> Connection {
        sysdeck_serving::serving(self.builder())
            .await
            .expect("connect to private bus")
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bus_leaves_nothing_behind() {
        let bus = PrivateBus::start();
        let folder = bus.folder.clone();
        assert!(bus.address().contains(&folder.display().to_string()));
        drop(bus);
        assert!(!folder.exists());
    }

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
