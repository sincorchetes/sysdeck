use std::time::Duration;

use sysdeck_testutil::PrivateBus;

use super::*;
use crate::discovery::fake_avahi::{Announcement, Answer, Script, serve};

const QUICK: Patience = Patience {
    browse: Duration::from_millis(500),
    resolve: Duration::from_millis(500),
};

fn nowhere() -> Roots {
    Roots {
        sys: "/nonexistent/sysdeck/sys".into(),
        udev: "/nonexistent/sysdeck/udev".into(),
    }
}

#[tokio::test]
async fn the_real_discovery_reads_the_files_and_asks_avahi_on_the_bus_it_was_given() {
    let mut script = Script::default();
    script.browsers.insert(
        "_ipp._tcp".into(),
        Announcement {
            items: vec![("Office".into(), "local".into())],
            all_for_now: true,
            failure: false,
        },
    );
    script.answers.insert(
        "Office".into(),
        Answer::new("office.local", "10.0.0.2", 631, &["rp=ipp/print", "URF=W8"]),
    );
    let bus = PrivateBus::start();
    let (_server, _) = serve(&bus, script).await;
    let local = Local::at(nowhere(), Some(bus.connect().await), QUICK);
    assert!(local.usb().is_empty(), "no sysfs, no printers, no failure");
    let found = local.network().await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].host.as_deref(), Some("office.local"));
}

#[tokio::test]
async fn avahi_that_is_not_on_the_bus_is_none() {
    let bus = PrivateBus::start();
    let local = Local::at(nowhere(), Some(bus.connect().await), QUICK);
    assert_eq!(local.network().await, None);
}

#[test]
fn the_system_discovery_looks_where_the_system_keeps_things() {
    let local = Local::system();
    assert_eq!(local.roots.sys, std::path::PathBuf::from("/sys"));
    assert!(
        local.bus.is_none(),
        "the system bus is opened when it is needed"
    );
    assert_eq!(local.patience.browse, Duration::from_secs(3));
    assert_eq!(local.patience.resolve, Duration::from_secs(3));
}

#[test]
fn the_real_discovery_lists_the_printers_of_the_tree_it_was_given() {
    let dir = std::env::temp_dir().join(format!("sysdeck-local-usb-{}", std::process::id()));
    let device = dir.join("sys/bus/usb/devices/1-1");
    let interface = dir.join("sys/bus/usb/devices/1-1:1.0");
    for folder in [&device, &interface] {
        std::fs::create_dir_all(folder).unwrap();
    }
    for (file, text) in [("idVendor", "03f0"), ("idProduct", "012a")] {
        std::fs::write(device.join(file), text).unwrap();
    }
    std::fs::write(interface.join("bInterfaceClass"), "07").unwrap();
    let roots = Roots {
        sys: dir.join("sys"),
        udev: dir.join("udev"),
    };
    let found = Local::at(roots, None, QUICK).usb();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].vendor_id, 0x03f0);
}
