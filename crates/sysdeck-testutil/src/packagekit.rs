//! The real PackageKit daemon with its `dummy` backend, for the tests of the Updates and Packages
//! panels: it lists made-up packages and changes nothing, so a panel can be tried against the
//! protocol as the real service speaks it and not only against a fake written from memory.
//!
//! The daemon keeps a database under its own prefix (in the store, on NixOS) that a user cannot
//! write, so it is started in a **user namespace** of its own with a folder of the test bound over
//! that place, and with the same user and group number inside as outside, which is how the bus
//! knows it. Nothing outside the namespace is touched.

use std::{
    os::unix::fs::MetadataExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use zbus::{fdo::DBusProxy, names::BusName};

use crate::PrivateBus;

const NAME: &str = "org.freedesktop.PackageKit";
const START_TIME: Duration = Duration::from_secs(15);

/// The daemon, running until this is dropped.
pub struct RealPackageKit {
    child: Child,
    dir: PathBuf,
}

/// Whether a user namespace can be made here: containers and some hardened kernels forbid it.
fn namespaces_allowed() -> bool {
    Command::new("unshare")
        .args(["--user", "--map-root-user", "--mount", "true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

async fn owner_exists(bus: &PrivateBus) -> bool {
    let connection = bus.connect().await;
    let Ok(proxy) = DBusProxy::new(&connection).await else {
        return false;
    };
    let Ok(name) = BusName::try_from(NAME) else {
        return false;
    };
    proxy.name_has_owner(name).await.unwrap_or(false)
}

impl RealPackageKit {
    /// Starts the daemon on `bus` and waits until it has its name there.
    ///
    /// `None` when user namespaces are not allowed on this machine (the test says so and goes
    /// on). **Panics** when `SYSDECK_PACKAGEKITD` is not set, as the development shell sets it:
    /// an integration test must not pass without running.
    pub async fn start(bus: &PrivateBus) -> Option<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let daemon = std::env::var("SYSDECK_PACKAGEKITD")
            .expect("SYSDECK_PACKAGEKITD must name packagekitd (it is set by the devenv shell)");
        if !namespaces_allowed() {
            eprintln!("user namespaces are not allowed here: the real PackageKit is not tried");
            return None;
        }
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-packagekit-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("make the folder of the daemon");
        let config = dir.join("PackageKit.conf");
        std::fs::write(
            &config,
            "[Daemon]\nDefaultBackend=dummy\nKeepCache=false\nUseNetworkManager=false\n",
        )
        .expect("write the configuration of the daemon");
        let me = std::fs::metadata("/proc/self").expect("read the owner of this process");
        // The daemon keeps its database in /var/lib/PackageKit, which a user cannot write and which
        // may not exist: inside the namespace a folder of memory stands over /var/lib for it. Then
        // it is started as the same user and group number as outside, which is how the bus knows it.
        let script = "mount -t tmpfs tmpfs /var/lib && mkdir /var/lib/PackageKit || exit 97; \
            exec unshare --user --map-user=\"$3\" --map-group=\"$4\" \
            \"$1\" --backend dummy --disable-timer --keep-environment --config=\"$2\"";
        let log =
            std::fs::File::create(dir.join("daemon.log")).expect("make the log of the daemon");
        let child = Command::new("unshare")
            .args([
                "--user",
                "--map-root-user",
                "--mount",
                "sh",
                "-c",
                script,
                "sh",
            ])
            .arg(&daemon)
            .arg(&config)
            .arg(me.uid().to_string())
            .arg(me.gid().to_string())
            .env("DBUS_SYSTEM_BUS_ADDRESS", bus.address())
            .stdin(Stdio::null())
            .stdout(log.try_clone().expect("share the log"))
            .stderr(log)
            .spawn()
            .expect("start the daemon of PackageKit");
        let started = Self { child, dir };
        let deadline = Instant::now() + START_TIME;
        while Instant::now() < deadline {
            if owner_exists(bus).await {
                return Some(started);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let log = std::fs::read_to_string(started.dir.join("daemon.log")).unwrap_or_default();
        panic!("the daemon of PackageKit did not take its name on the bus: {log}");
    }
}

impl Drop for RealPackageKit {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
