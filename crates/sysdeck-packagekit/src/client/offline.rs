//! Offline updates: downloaded now and installed by the system at its next start, before the
//! rest of it is up. Downloading is a transaction like any other; scheduling, cancelling and
//! asking how the last one went are PackageKit's `Offline` interface.

use zbus::{Proxy, proxy::MethodFlags};

use super::{MOST_UPDATES, ONLY_TRUSTED, PackageKit, ids_of};
use crate::{
    collected::Collected,
    error::Error,
    model::{MAX_SUMMARY, PackageId, clean},
    transaction::{Limits, Options, run},
};

/// `PkTransactionFlagEnum`: fetch what is needed and install nothing.
const ONLY_DOWNLOAD: u64 = 1 << 3;
/// What the machine does once the updates are installed.
const AFTERWARDS: &str = "reboot";

/// What there is of offline updates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offline {
    /// How many packages are downloaded and waiting.
    pub prepared: usize,
    /// Whether they are installed at the next start.
    pub scheduled: bool,
    /// How the last one went, until the system forgets it.
    pub last: Option<LastOffline>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastOffline {
    pub success: bool,
    pub packages: usize,
    /// PackageKit's own words, when it failed.
    pub error: String,
}

impl PackageKit {
    async fn offline_proxy(&self) -> Result<Proxy<'_>, Error> {
        Ok(zbus::proxy::Builder::new(&self.connection)
            .destination("org.freedesktop.PackageKit")
            .path("/org/freedesktop/PackageKit")
            .interface("org.freedesktop.PackageKit.Offline")
            // It changes with no signal that is waited for here.
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .await?)
    }

    /// What is waiting, and how the last one went. It needs no password.
    pub async fn offline(&self) -> Result<Offline, Error> {
        let proxy = self.offline_proxy().await?;
        // With nothing prepared, or nothing to tell, PackageKit answers with an error.
        let prepared = proxy
            .call::<_, _, Vec<String>>("GetPrepared", &())
            .await
            .map_or(0, |ids| ids.len());
        let last = proxy
            .call::<_, _, (bool, Vec<String>, u32, u64, u32, String)>("GetResults", &())
            .await
            .ok()
            .map(|(success, ids, _, _, _, words)| LastOffline {
                success,
                packages: ids.len(),
                error: clean(&words, MAX_SUMMARY, false),
            });
        Ok(Offline {
            prepared,
            scheduled: proxy.get_property("UpdateTriggered").await?,
            last,
        })
    }

    /// Fetches what these updates need, without installing anything.
    pub async fn download(&self, ids: &[PackageId], options: Options) -> Result<Collected, Error> {
        let ids = ids_of(ids, MOST_UPDATES)?;
        run(
            &self.connection,
            "UpdatePackages",
            &(ONLY_TRUSTED | ONLY_DOWNLOAD, ids),
            options,
            Limits::CHANGE,
        )
        .await
    }

    /// Has what was downloaded installed at the next start. It is a key press that asks.
    pub async fn schedule_offline(&self, interactive: bool) -> Result<(), Error> {
        self.ask_offline("Trigger", &(AFTERWARDS,), interactive)
            .await
    }

    /// Takes that back. What was downloaded stays.
    pub async fn cancel_offline(&self, interactive: bool) -> Result<(), Error> {
        self.ask_offline("Cancel", &(), interactive).await
    }

    async fn ask_offline<B>(&self, method: &str, body: &B, interactive: bool) -> Result<(), Error>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let flags = if interactive {
            MethodFlags::ALLOW_INTERACTIVE_AUTH
        } else {
            MethodFlags::empty()
        };
        self.offline_proxy()
            .await?
            .call_with_flags::<_, _, ()>(method, flags, body)
            .await?;
        Ok(())
    }
}
