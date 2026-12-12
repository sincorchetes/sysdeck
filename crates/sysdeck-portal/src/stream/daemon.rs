//! A PipeWire of its own for the tests, in a folder of its own, so nothing of the session is
//! touched.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// What a daemon needs for programs to make streams: no devices, no session manager.
const MINIMAL: &str = "
context.properties = {
    core.daemon = true
    core.name = pipewire-0
}
context.spa-libs = {
    support.* = support/libspa-support
}
context.modules = [
    { name = libpipewire-module-rt flags = [ ifexists nofail ] }
    { name = libpipewire-module-protocol-native }
    { name = libpipewire-module-access }
    { name = libpipewire-module-client-node }
    { name = libpipewire-module-adapter }
    { name = libpipewire-module-metadata }
    { name = libpipewire-module-link-factory }
]
";

/// A PipeWire that lives while this does, and takes its folder with it.
pub struct Daemon {
    child: Child,
    pub folder: PathBuf,
}

impl Daemon {
    pub fn start(name: &str) -> Option<Self> {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-portal-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).ok()?;
        // Not the configuration of the user: it may need modules this test has no use for.
        let config = folder.join("minimal.conf");
        fs::write(&config, MINIMAL).ok()?;
        let child = Command::new("pipewire")
            .arg("-c")
            .arg(&config)
            .env("PIPEWIRE_RUNTIME_DIR", &folder)
            .env("XDG_RUNTIME_DIR", &folder)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok();
        let Some(child) = child else {
            let _ = fs::remove_dir_all(&folder);
            return None;
        };
        let daemon = Self { child, folder };
        let socket = daemon.socket();
        let started = Instant::now();
        while !socket.exists() {
            if started.elapsed() > Duration::from_secs(10) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(daemon)
    }

    pub fn socket(&self) -> PathBuf {
        self.folder.join("pipewire-0")
    }

    /// What `pw-dump` says is there, or nothing if it cannot be asked.
    pub fn dump(&self) -> Option<String> {
        let out = Command::new("pw-dump")
            .env("PIPEWIRE_RUNTIME_DIR", &self.folder)
            .env("XDG_RUNTIME_DIR", &self.folder)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.folder);
    }
}
