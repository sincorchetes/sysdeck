#![allow(clippy::unwrap_used)]

use std::path::Path;

use super::*;

#[test]
fn each_grant_has_the_name_of_its_service_and_the_word_root_types() {
    let expected = [
        (GROUPS, "org.sysdeck.Groups1.Error.NotGranted", "groupd"),
        (
            REPOSITORIES,
            "org.sysdeck.Repositories1.Error.NotGranted",
            "repod",
        ),
        (NETWORK, "org.sysdeck.Network1.Error.NotGranted", "netd"),
        (SELINUX, "org.sysdeck.Selinux1.Error.NotGranted", "selinuxd"),
        (SYSCTL, "org.sysdeck.Sysctl1.Error.NotGranted", "sysctld"),
        (LOGIND, "org.sysdeck.Logind1.Error.NotGranted", "logindd"),
        (POWER, "org.sysdeck.Power1.Error.NotGranted", "powerd"),
        (FANS, "org.sysdeck.Fans1.Error.NotGranted", "fand"),
        (GPU, "org.sysdeck.Gpu1.Error.NotGranted", "gpud"),
    ];
    for (grant, error, name) in expected {
        assert_eq!(grant.error_name(), error);
        assert_eq!(grant.name(), name);
        assert_eq!(grant.command(), format!("sysdeck-grant enable {name}"));
    }
    assert_eq!(ALL, expected.map(|(grant, ..)| grant));
}

#[test]
fn every_grant_has_its_file_of_rules_in_the_package_and_no_file_is_without_one() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/grants");
    let mut files: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    let mut names: Vec<String> = ALL
        .iter()
        .map(|grant| format!("{}.conf", grant.name()))
        .collect();
    names.sort();
    assert_eq!(files, names);
}

#[test]
fn the_answer_has_the_name_of_the_service_and_says_the_command() {
    for grant in ALL {
        let fdo::Error::ZBus(error) = grant.refused() else {
            panic!("{grant:?}: the answer is not an error with a name of its own");
        };
        let zbus::Error::DBus(inner) = &error else {
            panic!("{grant:?}: {error:?}");
        };
        assert_eq!(inner.name().as_str(), grant.error_name());
        let said = inner.description().unwrap();
        assert!(said.contains(&grant.command()), "{said}");
        assert!(said.contains("has not been given the files"), "{said}");
        assert!(grant.is_refusal(&error));
        for other in ALL.into_iter().filter(|other| *other != grant) {
            assert!(!other.is_refusal(&error), "{other:?} is not {grant:?}");
        }
    }
}

#[test]
fn another_error_is_not_that_answer() {
    let denied = zbus::Error::FDO(Box::new(fdo::Error::AccessDenied("no".into())));
    let failed = zbus::Error::Failure("org.sysdeck.Groups1.Error.NotGranted".into());
    for grant in ALL {
        assert!(!grant.is_refusal(&denied));
        assert!(!grant.is_refusal(&failed));
        assert!(!grant.is_refusal(&zbus::Error::InvalidReply));
    }
}
