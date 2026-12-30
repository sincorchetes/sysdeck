//! What the sandbox of the units, the polkit file and the code say must not drift apart. The
//! point of the sub-services is that each holds only what its class needs, so each is checked.

use sysdeck_core::{
    wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_KEY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ, ZFS_USER},
    zfs::Class,
};

const SERVICE: &str = include_str!("../../../packaging/systemd/sysdeck-zfsd.service.in");
const POLICY: &str = include_str!("../../../data/polkit/org.sysdeck.policy");

/// The unit and the socket of a class.
fn unit(class: Class) -> (&'static str, &'static str) {
    match class {
        Class::Read => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-read@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-read.socket"),
        ),
        Class::Dataset => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-dataset@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-dataset.socket"),
        ),
        Class::Pool => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-pool@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-pool.socket"),
        ),
        Class::Create => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-create@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-create.socket"),
        ),
        Class::Destroy => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-destroy@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-destroy.socket"),
        ),
        Class::Key => (
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-key@.service.in"),
            include_str!("../../../packaging/systemd/sysdeck-zfs-run-key.socket"),
        ),
    }
}

fn has(unit: &str, line: &str) -> bool {
    unit.lines().any(|l| l == line)
}

#[test]
fn the_service_holds_no_privilege_and_waits_for_every_socket() {
    assert!(has(SERVICE, "CapabilityBoundingSet="));
    assert!(has(SERVICE, &format!("User={ZFS_USER}")));
    assert!(has(SERVICE, "BusName=org.sysdeck.Zfs1"));
    assert!(!SERVICE.contains("ReadWritePaths"));
    for class in Class::ALL {
        let socket = format!("sysdeck-zfs-run-{}.socket", class.word());
        assert!(SERVICE.contains(&socket), "{socket}");
    }
}

#[test]
fn each_class_runs_its_own_class_from_its_own_socket() {
    for class in Class::ALL {
        let (service, socket) = unit(class);
        let word = class.word();
        assert!(
            has(
                service,
                &format!("ExecStart=@LIBEXECDIR@/sysdeck-zfs-run {word}")
            ),
            "{word}"
        );
        let listen = class.socket(std::path::Path::new("/run"));
        assert!(
            has(socket, &format!("ListenStream={}", listen.display())),
            "{word}"
        );
        assert!(has(socket, &format!("SocketGroup={ZFS_USER}")), "{word}");
        assert!(has(socket, "SocketMode=0660"), "{word}");
    }
}

#[test]
fn only_reading_runs_with_no_capability_and_not_as_root() {
    let (read, _) = unit(Class::Read);
    assert!(has(read, "CapabilityBoundingSet=") && has(read, "DynamicUser=yes"));
    assert!(!read.contains("User=root") && !read.contains("CAP_"));
    for class in Class::ALL.into_iter().filter(|c| *c != Class::Read) {
        let (service, _) = unit(class);
        assert!(
            has(service, "CapabilityBoundingSet=CAP_SYS_ADMIN"),
            "{class:?}"
        );
        assert!(has(service, "User=root"), "{class:?}");
    }
}

#[test]
fn only_making_a_pool_may_open_disks() {
    for class in Class::ALL {
        let (service, _) = unit(class);
        assert!(
            has(service, "DevicePolicy=closed") && has(service, "DeviceAllow=/dev/zfs rw"),
            "{class:?}"
        );
        assert_eq!(
            service.contains("DeviceAllow=block-* rw"),
            class == Class::Create,
            "{class:?}"
        );
    }
}

#[test]
fn no_class_can_reach_systemd_the_network_or_write_anything() {
    for class in Class::ALL {
        let (service, _) = unit(class);
        let word = class.word();
        assert!(has(service, "RestrictAddressFamilies=AF_NETLINK"), "{word}");
        assert!(has(service, "IPAddressDeny=any"), "{word}");
        assert!(
            has(service, "TemporaryFileSystem=/run/systemd:ro"),
            "{word}"
        );
        assert!(
            has(
                service,
                "SystemCallFilter=~kill tkill tgkill rt_sigqueueinfo rt_tgsigqueueinfo pidfd_send_signal"
            ),
            "{word}"
        );
        assert!(has(service, "ProtectSystem=strict"), "{word}");
        assert!(has(service, "LimitCORE=0"), "{word}");
        assert!(has(service, "NoNewPrivileges=true"), "{word}");
        assert!(
            !service.contains("ReadWritePaths"),
            "{word}: /etc/zfs holds scripts that root runs"
        );
    }
}

#[test]
fn the_actions_are_owned_by_the_service_and_the_keys_are_asked_every_time() {
    for id in [
        ACTION_ZFS_READ,
        ACTION_ZFS_MANAGE,
        ACTION_ZFS_DESTROY,
        ACTION_ZFS_KEY,
    ] {
        let declared = POLICY
            .split(&format!("<action id=\"{id}\">"))
            .nth(1)
            .and_then(|rest| rest.split("</action>").next())
            .expect("declared");
        assert!(declared.contains(&format!("unix-user:{ZFS_USER}")), "{id}");
        let asked = if id == ACTION_ZFS_KEY {
            "auth_admin</"
        } else {
            "auth_admin_keep</"
        };
        assert!(declared.contains(asked), "{id}");
    }
}
