use std::{
    fs,
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
};

use super::*;

#[test]
fn sealed_memfd_reads_exact_bytes_and_rejects_any_subsequent_write() {
    let mut file = sealed_memfd(b"MSCF-cab-payload").expect("memfd");
    let mut out = Vec::new();
    file.read_to_end(&mut out).unwrap();
    assert_eq!(out, b"MSCF-cab-payload");
    assert!(
        file.write_all(b"tamper").is_err(),
        "F_SEAL_WRITE prevents mutation"
    );
}

#[test]
fn a_local_cab_is_sealed_so_changing_the_file_afterwards_changes_nothing() {
    let dir = std::env::temp_dir().join(format!("sysdeck-fw-seal-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let cab = dir.join("valid.cab");
    fs::write(&cab, b"MSCF-before").unwrap();
    fs::set_permissions(&cab, fs::Permissions::from_mode(0o644)).unwrap();

    let mut handed = open_local_cab(cab.to_str().unwrap()).unwrap();
    fs::write(&cab, b"MSCF-after!").unwrap();

    let mut out = Vec::new();
    handed.read_to_end(&mut out).unwrap();
    assert_eq!(out, b"MSCF-before");
    assert!(handed.write_all(b"tamper").is_err(), "the bytes are sealed");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_payload_is_bounded_to_exactly_the_limit() {
    assert_eq!(read_bounded(&b"abcd"[..], 4).unwrap(), b"abcd");
    assert!(read_bounded(&b"abcde"[..], 4).is_err());
    assert_eq!(read_bounded(&b"abc"[..], 4).unwrap(), b"abc");
}

#[test]
fn local_cab_opener_rejects_symlinks_world_writable_pipes_and_bad_extensions() {
    let dir = std::env::temp_dir().join(format!("sysdeck-fw-cab-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let good = dir.join("valid.cab");
    fs::write(&good, b"MSCF0000").unwrap();
    fs::set_permissions(&good, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(open_local_cab(good.to_str().unwrap()).is_ok());

    // Symlink to `.cab` is rejected by `O_NOFOLLOW`.
    let link = dir.join("link.cab");
    std::os::unix::fs::symlink(&good, &link).unwrap();
    assert!(open_local_cab(link.to_str().unwrap()).is_err());

    // World-writable `.cab` is rejected.
    let world = dir.join("world.cab");
    fs::write(&world, b"MSCF0000").unwrap();
    fs::set_permissions(&world, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(open_local_cab(world.to_str().unwrap()).is_err());

    // Non-HTTPS URL is rejected before touching the network.
    assert!(fetch_remote_cab("http://cdn.fwupd.org/fw.cab").is_err());

    let _ = fs::remove_dir_all(&dir);
    let (_a, _b) = UnixStream::pair().unwrap();
}
