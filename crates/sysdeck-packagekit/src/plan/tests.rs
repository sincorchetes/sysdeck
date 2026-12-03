use super::*;
use crate::model::{Daemon, PackageId};

fn package(info: Info, name: &str) -> Package {
    Package {
        info,
        id: PackageId::parse(&format!("{name};1.0;x86_64;repo")).unwrap(),
        summary: String::new(),
    }
}

#[test]
fn a_system_is_declarative_when_the_distribution_is_nixos() {
    let daemon = |distro: &str| Daemon {
        distro: distro.into(),
        ..Daemon::default()
    };
    assert!(daemon("nixos;26.05;x86_64").declarative());
    assert!(daemon("nixos").declarative());
    for other in ["fedora;40;x86_64", "debian;12;amd64", "", "nixos-like;1;x"] {
        assert!(!daemon(other).declarative(), "{other:?}");
    }
}

#[test]
fn a_plan_counts_what_would_change_once_for_each_package() {
    let packages = vec![
        package(Info::Downloading, "kernel"),
        package(Info::Updating, "kernel"),
        package(Info::Updating, "kernel"),
        package(Info::Updating, "bash"),
        package(Info::Installing, "libnew"),
        package(Info::Install, "libother"),
        package(Info::Removing, "oldlib"),
        package(Info::Obsolete, "ancient"),
        package(Info::Downgrading, "downer"),
        package(Info::Available, "ignored"),
        package(Info::Cleanup, "ignored"),
    ];
    let plan = Plan::of(&packages);
    assert_eq!(plan.updating, 2);
    assert_eq!(plan.installing, 2);
    assert_eq!(plan.downgrading, 1);
    assert_eq!(plan.removing, ["oldlib", "ancient"]);
    assert!(!plan.is_empty());
}

#[test]
fn a_plan_of_nothing_is_empty() {
    assert!(Plan::of(&[]).is_empty());
    assert!(Plan::of(&[package(Info::Downloading, "a")]).is_empty());
}
