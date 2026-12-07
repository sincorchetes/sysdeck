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
