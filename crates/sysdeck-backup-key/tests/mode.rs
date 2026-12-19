#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use sysdeck_backup_key::{CredName, Mode, Pcrs, Sealing};

#[test]
fn each_mode_is_a_flag_of_systemd_creds_and_the_two_with_a_tpm_say_it() {
    assert_eq!(Mode::Tpm2.flag(), "tpm2");
    assert_eq!(Mode::Tpm2AndHost.flag(), "host+tpm2");
    assert_eq!(Mode::Host.flag(), "host");
    assert!(Mode::Tpm2.uses_tpm() && Mode::Tpm2AndHost.uses_tpm() && !Mode::Host.uses_tpm());
}

#[test]
fn registers_are_zero_to_23_each_once_and_at_least_one() {
    assert_eq!(Pcrs::secure_boot().list(), [7]);
    assert_eq!(Pcrs::new(vec![11, 7, 0]).unwrap().list(), [0, 7, 11]);
    assert_eq!(Pcrs::new(vec![23]).unwrap().list(), [23]);
    for bad in [vec![], vec![24], vec![7, 7], vec![255]] {
        assert!(Pcrs::new(bad.clone()).is_err(), "{bad:?}");
    }
    assert!((0..24).all(|n| Pcrs::new(vec![n]).is_ok()));
    assert!(Pcrs::new((0..24).collect()).is_ok());
}

#[test]
fn the_options_of_systemd_creds_are_one_argument_each_and_the_host_has_no_registers() {
    let secure = Sealing::new(Mode::Tpm2, Pcrs::secure_boot());
    assert_eq!(secure.arguments(), ["--with-key=tpm2", "--tpm2-pcrs=7"]);
    assert_eq!(secure.describe(), "tpm2 pcrs=7");
    let both = Sealing::new(Mode::Tpm2AndHost, Pcrs::new(vec![7, 4]).unwrap());
    assert_eq!(
        both.arguments(),
        ["--with-key=host+tpm2", "--tpm2-pcrs=4+7"]
    );
    assert_eq!(both.describe(), "host+tpm2 pcrs=4+7");
    let host = Sealing::new(Mode::Host, Pcrs::secure_boot());
    assert_eq!(host.arguments(), ["--with-key=host"]);
    assert_eq!(host.describe(), "host");
    assert_eq!((host.mode(), host.pcrs().list()), (Mode::Host, &[7][..]));
}

#[test]
fn the_best_is_the_tpm_if_there_is_one_and_the_key_of_the_host_if_not() {
    assert_eq!(Sealing::best(true, Pcrs::secure_boot()).mode(), Mode::Tpm2);
    assert_eq!(Sealing::best(false, Pcrs::secure_boot()).mode(), Mode::Host);
}

#[test]
fn a_credential_name_is_plain() {
    assert_eq!(CredName::new("repokey").unwrap().as_str(), "repokey");
    assert!(CredName::new(&"a".repeat(64)).is_ok());
    for bad in ["", "-x", "a b", "a/b", "a:b", "é", "a\n", "a=b"] {
        assert!(CredName::new(bad).is_err(), "{bad:?}");
    }
    assert!(CredName::new(&"a".repeat(65)).is_err());
}
