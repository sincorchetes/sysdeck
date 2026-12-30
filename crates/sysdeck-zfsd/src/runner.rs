//! What `sysdeck-zfs-run` does with one request. **The only place that starts `zpool` and
//! `zfs`**, with an argument list built by `sysdeck_core::zfs`, no shell and nothing from the
//! environment. Before it changes anything it reads again what it is to change.

use std::path::Path;

use sysdeck_core::zfs::{
    Class, Command, Program, Request, mountpoint::plain_on_disk, prop::Property, protocol::Reply,
};

mod disks;
mod list;
mod system;

pub use system::SystemZfs;

/// Runs `zpool` or `zfs` and says what it printed, and whether a disk is free to be used.
pub trait Zfs {
    fn run(&self, command: &Command) -> Result<String, String>;
    fn device_free(&self, device: &str) -> Result<(), String>;
}

fn run(zfs: &impl Zfs, program: Program, args: &[&str]) -> Result<String, String> {
    let args = args.iter().map(|a| (*a).to_owned()).collect();
    zfs.run(&Command {
        program,
        args,
        stdin: None,
    })
}

/// The guid and health of the pool, or the guid of the dataset or snapshot, as they are now.
fn read_pinned(
    zfs: &impl Zfs,
    is_pool: bool,
    name: &str,
) -> Result<(String, Option<String>), String> {
    if is_pool {
        let out = run(
            zfs,
            Program::Zpool,
            &["list", "-Hp", "-o", "guid,health", name],
        )?;
        let (guid, health) = out
            .trim()
            .split_once('\t')
            .ok_or("that pool is not there any more")?;
        return Ok((guid.to_owned(), Some(health.to_owned())));
    }
    let out = run(
        zfs,
        Program::Zfs,
        &["list", "-Hp", "-t", "all", "-o", "guid", name],
    )?;
    match out.trim() {
        "" => Err("that is not there any more".to_owned()),
        guid => Ok((guid.to_owned(), None)),
    }
}

/// What was confirmed is what is changed: the same guid, and a pool that is well.
fn verify(zfs: &impl Zfs, request: &Request) -> Result<(), String> {
    let Some((is_pool, name, guid)) = request.pinned() else {
        return Ok(());
    };
    let (now, health) = read_pinned(zfs, is_pool, name)?;
    if now != guid {
        return Err("it is not what was chosen any more".to_owned());
    }
    match health.as_deref() {
        Some("ONLINE") | None => Ok(()),
        Some(other) => Err(format!("the pool is {other}, not ONLINE")),
    }
}

/// A dataset is destroyed only when nothing hangs from it, because nothing here is recursive.
fn check_alone(zfs: &impl Zfs, request: &Request) -> Result<(), String> {
    let Request::DestroyDataset { name, .. } = request else {
        return Ok(());
    };
    let out = run(
        zfs,
        Program::Zfs,
        &["list", "-Hp", "-t", "all", "-o", "name", "-r", name],
    )?;
    if out.lines().filter(|line| !line.is_empty()).count() > 1 {
        return Err("it has datasets or snapshots under it: remove them first".to_owned());
    }
    Ok(())
}

/// A mountpoint is set only where nothing on the way leads elsewhere: no link, and folders of
/// root that nobody else may change (`mountpoint.rs`).
fn check_mountpoint(request: &Request) -> Result<(), String> {
    match request {
        Request::SetProperty {
            property: Property::Mountpoint,
            value,
            ..
        } if value.starts_with('/') => plain_on_disk(Path::new("/"), value, ROOT),
        _ => Ok(()),
    }
}

/// The user that owns the folders a mountpoint may go through.
const ROOT: u32 = 0;

fn check_devices(zfs: &impl Zfs, request: &Request) -> Result<(), String> {
    match request {
        Request::CreatePool { devices, .. } => devices.iter().try_for_each(|d| zfs.device_free(d)),
        _ => Ok(()),
    }
}

/// Does what was asked and says what there is afterwards.
pub fn answer(zfs: &impl Zfs, request: &Request, class: Class) -> Reply {
    // Each sub-service serves its own class and nothing else, whatever reaches its socket.
    if request.class() != class {
        return Err(format!("this is not the {} service of ZFS", class.word()));
    }
    if let Some(command) = request.command() {
        verify(zfs, request)?;
        check_alone(zfs, request)?;
        check_mountpoint(request)?;
        check_devices(zfs, request)?;
        zfs.run(&command)?;
    }
    list::listing(zfs)
}

#[cfg(test)]
mod tests;
