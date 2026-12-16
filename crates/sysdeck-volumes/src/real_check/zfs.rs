//! ZFS: a pool, datasets, snapshots, properties, a scrub, encrypted datasets with their keys, and
//! destroying and exporting, through `sysdeck-zfsd` and its six sub-services on a real ZFS.

use sysdeck_core::zfs::{Request, listing::Listing};

use super::{Report, offered_pin, settle};
use crate::{
    storage::Storage,
    udisks::Conn,
    zfs::{bus::Bus, model::Action},
};

const SECRET: &str = "correct horse battery staple";

async fn listing(bus: &Bus) -> Result<Listing, String> {
    bus.read()
        .await
        .map(|s| s.listing)
        .map_err(|e| format!("{e:?}"))
}

/// Asks for what the words say, as the tab does.
pub async fn ask(bus: &Bus, fields: &[&str]) -> Result<(), String> {
    let request = Request::from_fields(fields).map_err(|e| format!("{e:?}"))?;
    let done = bus
        .act(Action::Run(request))
        .await
        .map_err(|e| format!("{e:?}"));
    settle().await;
    done
}

pub async fn pool_guid(bus: &Bus, name: &str) -> Result<String, String> {
    let found = listing(bus)
        .await?
        .pools
        .into_iter()
        .find(|p| p.name == name);
    found
        .map(|p| p.guid)
        .ok_or_else(|| format!("no pool {name}"))
}

async fn guid(bus: &Bus, name: &str) -> Result<String, String> {
    let found = listing(bus)
        .await?
        .datasets
        .into_iter()
        .find(|d| d.name == name);
    found
        .map(|d| d.guid)
        .ok_or_else(|| format!("no dataset {name}"))
}

/// A pool of `kind` made of `devices`.
pub async fn make_pool(
    r: &mut Report,
    bus: &Bus,
    name: &str,
    kind: &str,
    devices: &[&str],
) -> bool {
    let mut fields = vec!["create-pool", name, kind];
    fields.extend(devices);
    r.step(
        &format!("make the {kind} pool {name}"),
        ask(bus, &fields).await,
    )
    .is_some()
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [first, second] = devices else {
        r.check("two devices were given", false, devices.len());
        return;
    };
    let (bus, conn) = (Bus::default(), Conn::default());
    r.step("list with no pool", listing(&bus).await);
    for device in devices {
        r.step(
            &format!("{device} is offered as a free disk"),
            offered_pin(&conn, device).await,
        );
    }
    r.refused(
        "a disk that does not exist is refused",
        ask(
            &bus,
            &["create-pool", "bad", "stripe", "/dev/does-not-exist"],
        )
        .await,
    );
    if !make_pool(r, &bus, "chk", "mirror", &[first, second]).await {
        return;
    }
    let pool = listing(&bus)
        .await
        .ok()
        .and_then(|l| l.pools.into_iter().find(|p| p.name == "chk"));
    r.check(
        "the pool is listed and ONLINE",
        pool.as_ref().is_some_and(|p| p.health == "ONLINE"),
        format!("{pool:?}"),
    );

    r.step(
        "make a dataset",
        ask(&bus, &["create-dataset", "chk/data"]).await,
    );
    let Ok(data) = guid(&bus, "chk/data").await else {
        r.check("the dataset is listed", false, "it is not");
        return;
    };
    r.step(
        "set compression",
        ask(&bus, &["set", "chk/data", &data, "compression", "lz4"]).await,
    );
    r.refused(
        "a property that is not on the list is refused",
        ask(&bus, &["set", "chk/data", &data, "sharenfs", "on"]).await,
    );
    r.refused(
        "a guid that is not the dataset's is refused",
        ask(&bus, &["set", "chk/data", "1", "atime", "off"]).await,
    );
    r.step(
        "make a snapshot",
        ask(&bus, &["snapshot", "chk/data", &data, "s1"]).await,
    );
    let snaps = listing(&bus).await.map(|l| l.snapshots).unwrap_or_default();
    r.check(
        "the snapshot is listed",
        snaps.iter().any(|s| s.name == "chk/data@s1"),
        format!("{snaps:?}"),
    );

    if let Ok(pool) = pool_guid(&bus, "chk").await {
        r.step("start a scrub", ask(&bus, &["scrub", "chk", &pool]).await);
        let scan = listing(&bus)
            .await
            .ok()
            .and_then(|l| l.pools.into_iter().next())
            .map(|p| p.scan);
        println!("scan line: {scan:?}");
    }

    encrypted(r, &bus).await;

    r.refused(
        "a dataset with a snapshot is not destroyed",
        ask(&bus, &["destroy-dataset", "chk/data", &data]).await,
    );
    if let Some(snap) = listing(&bus)
        .await
        .ok()
        .and_then(|l| l.snapshots.into_iter().find(|s| s.name == "chk/data@s1"))
    {
        r.step(
            "destroy the snapshot",
            ask(&bus, &["destroy-snapshot", &snap.name, &snap.guid]).await,
        );
    }
    r.step(
        "destroy the dataset",
        ask(&bus, &["destroy-dataset", "chk/data", &data]).await,
    );
    if let Ok(pool) = pool_guid(&bus, "chk").await {
        r.step(
            "export the pool, with no cache file to write",
            ask(&bus, &["export", "chk", &pool]).await,
        );
    }
    let after = listing(&bus).await.map(|l| l.pools).unwrap_or_default();
    r.check(
        "the pool is not listed once exported",
        !after.iter().any(|p| p.name == "chk"),
        format!("{after:?}"),
    );
}

/// An encrypted dataset made, locked, refused a wrong passphrase and opened with the right one.
async fn encrypted(r: &mut Report, bus: &Bus) {
    r.step(
        "make an encrypted dataset",
        ask(bus, &["create-encrypted", "chk/vault", SECRET]).await,
    );
    let state = || async {
        listing(bus)
            .await
            .ok()
            .and_then(|l| l.datasets.into_iter().find(|d| d.name == "chk/vault"))
    };
    let vault = state().await;
    r.check(
        "it is encrypted and its key is loaded",
        vault
            .as_ref()
            .is_some_and(|d| d.is_encrypted() && !d.is_locked()),
        format!("{vault:?}"),
    );
    let Some(vault) = vault else { return };
    r.step(
        "unload its key",
        ask(bus, &["unload-key", "chk/vault", &vault.guid]).await,
    );
    r.check(
        "it is locked",
        state().await.is_some_and(|d| d.is_locked()),
        "it is not",
    );
    r.refused(
        "a wrong passphrase does not load the key",
        ask(
            bus,
            &["load-key", "chk/vault", &vault.guid, "not the passphrase"],
        )
        .await,
    );
    r.step(
        "the right passphrase loads the key",
        ask(bus, &["load-key", "chk/vault", &vault.guid, SECRET]).await,
    );
    r.check(
        "it is open again",
        state().await.is_some_and(|d| !d.is_locked()),
        "it is locked",
    );
    r.step(
        "unload the key to leave it locked",
        ask(bus, &["unload-key", "chk/vault", &vault.guid]).await,
    );
}
