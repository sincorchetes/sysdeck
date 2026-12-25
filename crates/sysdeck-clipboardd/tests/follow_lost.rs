//! A service that follows nothing ends with a failure, so that the user manager starts it again.

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use sysdeck_testutil::PrivateBus;

#[test]
fn without_a_compositor_the_service_ends_with_a_failure_and_says_why() {
    let bus = PrivateBus::start();
    let home = std::env::temp_dir().join(format!("sysdeck-clipboardd-lost-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_sysdeck-clipboardd"))
        .env("DBUS_SESSION_BUS_ADDRESS", bus.address())
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &home)
        .env("XDG_RUNTIME_DIR", &home)
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("WAYLAND_SOCKET")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = child.wait_with_output().unwrap();
    let _ = std::fs::remove_dir_all(&home);
    let said = String::from_utf8_lossy(&output.stderr);
    let status = status.expect("the service stayed up with nothing to follow");
    assert_eq!(status.code(), Some(1), "{said}");
    assert!(
        said.contains("the clipboard is no longer followed"),
        "{said}"
    );
}
