//! The part of dimming that is asked of the compositor, for the monitors with no backlight.

use super::tests::{Sysfs, asked, logind};
use super::*;

fn compositor_folders(sysfs: &Sysfs) -> Folders {
    Folders {
        config: sysfs.path().join("config"),
        session: sysfs.path().join("session"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_with_no_backlight_has_the_compositor_dim_and_undim() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    let folders = compositor_folders(&sysfs);
    let mut dimmer = Dimmer::at(sysfs.path().join("no-lights")).asking(Some(folders.clone()));

    dimmer.dim(&system).await.unwrap();
    let first = dim::asked(&folders);
    assert!(first.is_some());
    assert!(dimmer.is_dimmed());
    // Dimmed again while dimmed asks for nothing new.
    dimmer.dim(&system).await.unwrap();
    assert_eq!(dim::asked(&folders), first);

    dimmer.restore(&system).await.unwrap();
    assert_eq!(dim::asked(&folders), None);
    assert!(!dimmer.is_dimmed());
    assert!(asked(&calls).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn each_dimming_is_a_new_request_for_the_compositor() {
    let (system, _calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    let folders = compositor_folders(&sysfs);
    let mut dimmer = Dimmer::at(sysfs.path().join("no-lights")).asking(Some(folders.clone()));

    dimmer.dim(&system).await.unwrap();
    let first = dim::asked(&folders).unwrap();
    dimmer.restore(&system).await.unwrap();
    dimmer.dim(&system).await.unwrap();

    assert_ne!(dim::asked(&folders).unwrap(), first);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_with_a_backlight_is_dimmed_both_ways() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    let folders = compositor_folders(&sysfs);
    let mut dimmer = Dimmer::at(sysfs.path()).asking(Some(folders.clone()));

    dimmer.dim(&system).await.unwrap();
    assert_eq!(asked(&calls), ["backlight intel_backlight 300"]);
    assert!(dim::asked(&folders).is_some());

    sysfs.now("intel_backlight", 300);
    dimmer.restore(&system).await.unwrap();
    assert_eq!(dim::asked(&folders), None);
    assert_eq!(asked(&calls).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compositor_that_cannot_be_asked_does_not_stop_the_backlight() {
    let (system, calls, _server, _bus) = logind().await;
    let sysfs = Sysfs::new();
    sysfs.light("intel_backlight", "1000", "2000");
    // Under a file, so the folder of the request cannot be made.
    fs::write(sysfs.path().join("session"), "a file").unwrap();
    let mut dimmer = Dimmer::at(sysfs.path()).asking(Some(compositor_folders(&sysfs)));

    dimmer.dim(&system).await.unwrap();

    assert_eq!(asked(&calls), ["backlight intel_backlight 300"]);
}
