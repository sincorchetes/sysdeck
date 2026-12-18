mod common;

use std::{
    os::unix::{fs::MetadataExt, net::UnixListener},
    time::{Duration, Instant},
};

use common::*;
use sysdeck_ipp::{
    Client, Error,
    wire::{Attribute, Group, GroupKind},
};

#[test]
fn a_missing_socket_means_cups_is_not_running() {
    let error = Client::at("/nonexistent-folder/cups.sock")
        .get_printers()
        .unwrap_err();
    assert_eq!(error, Error::NotRunning);
    assert_eq!(error.to_string(), "CUPS is not running");
}

#[test]
fn a_socket_nobody_listens_on_means_cups_is_not_running() {
    let fake = serve(vec![]);
    let path = fake.path.clone();
    let stale = path.with_file_name("stale.sock");
    drop(UnixListener::bind(&stale).unwrap());
    assert_eq!(Client::at(&stale).get_printers(), Err(Error::NotRunning));
    drop(fake);
}

#[test]
fn a_server_that_says_nothing_ends_at_the_deadline() {
    let fake = serve(vec![Reply::Silent(Duration::from_millis(1200))]);
    let started = Instant::now();
    let error = fake
        .client()
        .with_timeout(Duration::from_millis(300))
        .get_printers()
        .unwrap_err();
    assert_eq!(error, Error::Timeout);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_server_that_drips_a_byte_at_a_time_ends_at_the_deadline_too() {
    let slow = http_ok(&[1, 1, 0, 0, 0, 0, 0, 1, 1, 3]);
    let fake = serve(vec![Reply::Drip(slow, Duration::from_millis(80))]);
    let started = Instant::now();
    let error = fake
        .client()
        .with_timeout(Duration::from_millis(400))
        .get_printers()
        .unwrap_err();
    assert_eq!(error, Error::Timeout);
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn a_socket_of_the_wrong_owner_is_not_used() {
    let fake = serve(vec![ok(vec![])]);
    let uid = std::fs::metadata(&fake.path).unwrap().uid();
    assert_eq!(
        Client::at(&fake.path)
            .requiring_owner(uid + 1)
            .get_printers(),
        Err(Error::UntrustedPeer)
    );
    assert!(
        Client::at(&fake.path)
            .requiring_owner(uid)
            .get_printers()
            .is_ok()
    );
}

#[test]
fn something_that_is_not_a_socket_is_not_used() {
    let fake = serve(vec![]);
    let file = fake.path.with_file_name("plain");
    std::fs::write(&file, b"x").unwrap();
    let uid = std::fs::metadata(&file).unwrap().uid();
    assert_eq!(
        Client::at(&file).requiring_owner(uid).get_printers(),
        Err(Error::UntrustedPeer)
    );
    let link = fake.path.with_file_name("link");
    std::os::unix::fs::symlink(&fake.path, &link).unwrap();
    assert_eq!(
        Client::at(&link).requiring_owner(uid).get_printers(),
        Err(Error::UntrustedPeer)
    );
}

#[test]
fn the_local_client_looks_at_the_socket_of_cups() {
    assert_eq!(sysdeck_ipp::CUPS_SOCKET, "/run/cups/cups.sock");
    let error = Client::local().get_job(id(1));
    assert!(matches!(
        error,
        Err(Error::NotRunning
            | Error::UntrustedPeer
            | Error::Io(_)
            | Error::Http(_)
            | Error::Wire(_)
            | Error::Ipp { .. }
            | Error::Timeout)
    ));
}

#[test]
fn a_group_of_the_wrong_kind_is_ignored() {
    let job_for_printers = Group::new(GroupKind::Job, vec![Attribute::integer("job-id", 1)]);
    let fake = serve(vec![ok(vec![job_for_printers])]);
    assert!(fake.client().get_printers().unwrap().is_empty());
}
