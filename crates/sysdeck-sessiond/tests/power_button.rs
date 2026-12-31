//! `sysdeck-sessiond --power-button`, as the window manager runs it: it answers the press once and
//! ends, and never stays to follow the machine.

#![allow(clippy::unwrap_used)]

use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use sysdeck_testutil::PrivateBus;

/// Far longer than one answer takes, even with nobody on the bus to give it.
const PATIENCE: Duration = Duration::from_secs(10);

#[test]
fn the_power_button_is_answered_and_the_program_ends() {
    let bus = PrivateBus::start();
    let mut sessiond = Command::new(env!("CARGO_BIN_EXE_sysdeck-sessiond"))
        .arg("--power-button")
        .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
        .env("DBUS_SYSTEM_BUS_ADDRESS", bus.address())
        .env("XDG_RUNTIME_DIR", "/nonexistent")
        .env_remove("WAYLAND_DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + PATIENCE;
    while sessiond.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            sessiond.kill().unwrap();
            sessiond.wait().unwrap();
            panic!("sysdeck-sessiond --power-button is still running");
        }
        thread::sleep(Duration::from_millis(50));
    }
}
