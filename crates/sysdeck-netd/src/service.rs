//! The `org.sysdeck.Network1` D-Bus object.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require, require_for};
use sysdeck_core::{
    grant,
    netplan::{CONFIRM_SECONDS, Change, encode_ip},
    wire::{ACTION_NETWORK_MANAGE, ACTION_NETWORK_READ},
};
use tokio::runtime::Handle;
use zbus::{Connection, fdo, interface, message::Header, names::BusName};

use crate::{
    apply::Apply,
    trial::{Failure, Trial, disk},
    yaml::{self, Refusal},
};

/// One interface as it crosses D-Bus: name, section, file, enabled, built over, IP settings.
pub type Row = (String, String, String, bool, Vec<String>, Vec<String>);

pub struct NetworkService<N, A, J> {
    trial: Trial<N>,
    authorizer: A,
    journal: J,
    /// zbus calls on its own executor; timers and the waiting live on this runtime.
    runtime: Handle,
}

impl<N, A, J> NetworkService<N, A, J> {
    /// Must be called inside a Tokio runtime.
    pub fn new(trial: Trial<N>, authorizer: A, journal: J) -> Self {
        Self {
            trial,
            authorizer,
            journal,
            runtime: Handle::current(),
        }
    }
}

fn refused(refusal: Refusal) -> fdo::Error {
    let text = match refusal {
        Refusal::Unreadable(file) => format!("{file} cannot be understood; nothing was changed"),
        Refusal::Missing => "netplan declares no such interface".into(),
        Refusal::Exists => "an interface of that name is already declared".into(),
        Refusal::Several => "it is declared in several files; change it there".into(),
        Refusal::Complex => "its addresses have options that a rewrite would lose".into(),
        Refusal::NotVirtual => "a physical interface is not deleted".into(),
        Refusal::InUse => "it is in use: it has addresses, or something is built on it".into(),
    };
    fdo::Error::Failed(text)
}

fn failed(failure: Failure) -> fdo::Error {
    match failure {
        Failure::Refused(refusal) => refused(refusal),
        Failure::Busy => fdo::Error::Failed("another change waits to be confirmed".into()),
        Failure::NotYours => fdo::Error::AccessDenied("there is no change of yours waiting".into()),
        Failure::NotGranted => grant::NETWORK.refused(),
        Failure::Disk(reason) => fdo::Error::Failed(reason),
        Failure::NotApplied(reason) => {
            fdo::Error::Failed(format!("not applied, and put back as it was: {reason}"))
        }
    }
}

async fn uid_of(connection: &Connection, header: &Header<'_>) -> fdo::Result<u32> {
    let unknown = || fdo::Error::AccessDenied("the caller cannot be told".into());
    let sender = header.sender().ok_or_else(unknown)?.clone();
    let bus = fdo::DBusProxy::new(connection).await?;
    bus.get_connection_unix_user(BusName::Unique(sender)).await
}

#[interface(name = "org.sysdeck.Network1")]
impl<N, A, J> NetworkService<N, A, J>
where
    N: Apply + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// The interfaces netplan declares. Passwords in its files are never sent.
    async fn interfaces(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<Vec<Row>> {
        require(&self.authorizer, &header, ACTION_NETWORK_READ, interactive).await?;
        let files = self.trial.files().read().map_err(|e| failed(disk(e)))?;
        let found = yaml::interfaces(&files).map_err(refused)?;
        Ok(found
            .into_iter()
            .map(|i| {
                let ip = encode_ip(&i.ip);
                let section = i.section.key().to_owned();
                (i.name, section, i.file, i.enabled, i.over, ip)
            })
            .collect())
    }

    /// Makes a change and applies it. It is undone unless `Confirm` is called within the
    /// seconds returned.
    async fn apply(
        &self,
        verb: String,
        words: Vec<String>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<u32> {
        let change = Change::decode(&verb, &words)
            .ok_or_else(|| fdo::Error::InvalidArgs("not a change sysdeck makes".into()));
        let what = match &change {
            Ok(change) => format!("network {} {}", change.encode().0, change.name()),
            Err(_) => "a network change that cannot be".to_owned(),
        };
        let result = self.start(change, interactive, &header, connection).await;
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result.map(|()| CONFIRM_SECONDS)
    }

    async fn confirm(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = match uid_of(connection, &header).await {
            Ok(uid) => self.trial.confirm(uid).await.map_err(failed),
            Err(e) => Err(e),
        };
        note_request(&self.journal, connection, &header, "confirm", 0, &result).await;
        result
    }

    async fn revert(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = match uid_of(connection, &header).await {
            Ok(uid) => {
                let trial = self.trial.clone();
                let task = self.runtime.spawn(async move { trial.revert(uid).await });
                match task.await {
                    Ok(done) => done.map_err(failed),
                    Err(e) => Err(fdo::Error::Failed(e.to_string())),
                }
            }
            Err(e) => Err(e),
        };
        note_request(&self.journal, connection, &header, "revert", 0, &result).await;
        result
    }
}

impl<N, A, J> NetworkService<N, A, J>
where
    N: Apply + Send + Sync + 'static,
    A: Authorizer,
    J: Journal,
{
    async fn start(
        &self,
        change: fdo::Result<Change>,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> fdo::Result<()> {
        let change = change?;
        let about = Details::none()
            .with("change", change.encode().0)
            .with("interface", change.name());
        let action = ACTION_NETWORK_MANAGE;
        require_for(&self.authorizer, header, action, &about, interactive).await?;
        let uid = uid_of(connection, header).await?;
        let trial = self.trial.clone();
        let runtime = self.runtime.clone();
        let task = self
            .runtime
            .spawn(async move { trial.start(&change, uid, &runtime).await });
        match task.await {
            Ok(done) => done.map_err(failed),
            Err(e) => Err(fdo::Error::Failed(e.to_string())),
        }
    }
}
