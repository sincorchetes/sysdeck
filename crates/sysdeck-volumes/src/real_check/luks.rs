//! LUKS: volumes made and unlocked through UDisks2, offered as disks, and given to a ZFS pool and
//! to a Btrfs filesystem; and the Disks panel's lock, which must be refused while they are used.

use std::collections::HashMap;

use zbus::{OwnedObjectPath, Variant, proxy::MethodFlags};

use super::{Report, blocks, offered_pin, settle, zfs};
use crate::{btrfs, udisks::Conn, zfs::bus::Bus as ZfsBus};

const PASSPHRASE: &str = "luks passphrase of the check";
const IF_BLOCK: &str = "org.freedesktop.UDisks2.Block";
const IF_ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";

async fn block_of(conn: &Conn, device: &str) -> Result<String, String> {
    let all = blocks(conn).await.map_err(|e| format!("{e:?}"))?;
    all.0
        .iter()
        .find(|b| b.device == device)
        .map(|b| b.path.clone())
        .ok_or_else(|| format!("no block {device}"))
}

/// Makes `device` a LUKS2 volume, unlocks it and gives the device of its opened contents.
async fn unlocked(conn: &Conn, device: &str) -> Result<(String, String), String> {
    let block = block_of(conn, device).await?;
    let mut options: HashMap<&str, Variant> = HashMap::new();
    options.insert("encrypt.passphrase", Variant::from(PASSPHRASE));
    options.insert("encrypt.type", Variant::from("luks2"));
    let proxy = conn
        .proxy(&block, IF_BLOCK)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let flags = MethodFlags::ALLOW_INTERACTIVE_AUTH;
    proxy
        .call_with_flags::<_, _, ()>("Format", flags, &("empty", options))
        .await
        .map_err(|e| e.to_string())?;
    settle().await;
    // UDisks2 leaves the volume it has just made unlocked; one that is not is unlocked here.
    let clear = match cleartext(conn, &block).await? {
        Some(clear) => clear,
        None => {
            let none: HashMap<&str, Variant> = HashMap::new();
            let encrypted = conn
                .proxy(&block, IF_ENCRYPTED)
                .await
                .map_err(|e| format!("{e:?}"))?;
            let opened: Option<OwnedObjectPath> = encrypted
                .call_with_flags("Unlock", flags, &(PASSPHRASE, none))
                .await
                .map_err(|e| e.to_string())?;
            settle().await;
            opened.ok_or("Unlock said nothing")?.to_string()
        }
    };
    let all = blocks(conn).await.map_err(|e| format!("{e:?}"))?;
    let device = all
        .get(&clear)
        .map(|b| b.device.clone())
        .ok_or("the opened contents are not described")?;
    Ok((block, device))
}

/// The opened contents of the LUKS volume at `block`, if it is unlocked.
async fn cleartext(conn: &Conn, block: &str) -> Result<Option<String>, String> {
    let all = blocks(conn).await.map_err(|e| format!("{e:?}"))?;
    Ok(all.get(block).and_then(|b| b.cleartext.clone()))
}

async fn lock(conn: &Conn, block: &str) -> Result<(), String> {
    let none: HashMap<&str, Variant> = HashMap::new();
    let proxy = conn
        .proxy(block, IF_ENCRYPTED)
        .await
        .map_err(|e| format!("{e:?}"))?;
    proxy
        .call_with_flags::<_, _, ()>("Lock", MethodFlags::ALLOW_INTERACTIVE_AUTH, &(none,))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [for_zfs, for_btrfs] = devices else {
        r.check("two devices were given", false, devices.len());
        return;
    };
    let conn = Conn::default();
    // A LUKS volume that is locked is a disk with something on it, not a pool's disk.
    let Some((zfs_block, zfs_clear)) = r.step(
        "make and unlock a LUKS volume for ZFS",
        unlocked(&conn, for_zfs).await,
    ) else {
        return;
    };
    let Some((btrfs_block, btrfs_clear)) = r.step(
        "make and unlock a LUKS volume for Btrfs",
        unlocked(&conn, for_btrfs).await,
    ) else {
        return;
    };
    println!("opened contents: {zfs_clear} and {btrfs_clear}");
    for clear in [&zfs_clear, &btrfs_clear] {
        r.step(
            &format!("{clear} is offered as an unlocked LUKS disk"),
            offered_pin(&conn, clear).await,
        );
    }
    r.refused(
        "the locked LUKS volume itself is not offered",
        offered_pin(&conn, for_zfs).await,
    );

    let bus = ZfsBus::default();
    if zfs::make_pool(r, &bus, "luksz", "stripe", &[&zfs_clear]).await {
        let listed = zfs::pool_guid(&bus, "luksz").await;
        r.check(
            "the pool on the LUKS volume is listed",
            listed.is_ok(),
            format!("{listed:?}"),
        );
    }
    let fs_bus = btrfs::bus::Bus::default();
    let made = super::btrfs::make(
        r,
        &fs_bus,
        &conn,
        "luksb",
        "single",
        std::slice::from_ref(&btrfs_clear),
    )
    .await;
    r.check(
        "the Btrfs filesystem on the LUKS volume is listed",
        made.is_some(),
        "it is not",
    );
    // A filesystem that is not mounted does not hold the volume: it is locked when it is used.
    if let Some(made) = &made {
        r.step(
            "mount the Btrfs filesystem on the LUKS volume",
            super::btrfs::mount(&conn, &made.block).await,
        );
    }

    r.refused(
        "a LUKS volume that is in use is not locked (ZFS)",
        lock(&conn, &zfs_block).await,
    );
    r.refused(
        "a LUKS volume that is in use is not locked (Btrfs)",
        lock(&conn, &btrfs_block).await,
    );
    if let Ok(pool) = zfs::pool_guid(&bus, "luksz").await {
        r.step(
            "export the pool",
            zfs::ask(&bus, &["export", "luksz", &pool]).await,
        );
        r.step(
            "lock the volume once nothing uses it",
            lock(&conn, &zfs_block).await,
        );
    }
}
