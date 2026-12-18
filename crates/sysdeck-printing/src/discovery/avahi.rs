//! Network printers from avahi over the system bus (`org.freedesktop.Avahi`), read-only: browse
//! `_ipps._tcp`, `_ipp._tcp` and `_printer._tcp`, then resolve what was found. avahi is not
//! started for this (its name must already have an owner). Names, text and TXT records are chosen
//! by whoever is on the network: counts are bounded and each field goes through `txt` and
//! `SafeText` before it is kept.

use std::{collections::HashSet, num::NonZeroUsize, time::Duration};

use futures_util::{StreamExt as _, future::join_all};
use sysdeck_ipp::SafeText;
use tokio::time::timeout;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy,
    fdo::DBusProxy,
    message::{Message, Type},
    names::BusName,
};

use super::{
    model::{MOST_NETWORK, NetworkPrinter, ServiceKind, TEXT_WIDTH},
    txt,
};

const SERVICE: &str = "org.freedesktop.Avahi";
const SERVER: &str = "org.freedesktop.Avahi.Server";
const BROWSER: &str = "org.freedesktop.Avahi.ServiceBrowser";
/// Every interface and every protocol, for avahi.
const ANY: i32 = -1;
/// Signals kept for a browser while they are read.
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(256).unwrap();
/// A name of a service or a domain is at most this long (DNS).
const MOST_NAME_BYTES: usize = 255;

/// How long avahi is waited for.
#[derive(Debug, Clone, Copy)]
pub struct Patience {
    /// To hear what is on the network, for each type.
    pub browse: Duration,
    /// To resolve one service.
    pub resolve: Duration,
}

impl Patience {
    pub const USUAL: Self = Self {
        browse: Duration::from_secs(3),
        resolve: Duration::from_secs(3),
    };
}

/// A service heard of, not yet resolved.
struct Heard {
    interface: i32,
    protocol: i32,
    name: String,
    kind: ServiceKind,
    domain: String,
}

/// The printers announced on the network, or `None` if avahi is not on the bus.
pub async fn search(conn: &Connection, patience: Patience) -> Option<Vec<NetworkPrinter>> {
    if !running(conn).await {
        return None;
    }
    let server = Proxy::new(conn, SERVICE, "/", SERVER).await.ok()?;
    let heard = join_all(
        ServiceKind::ALL
            .into_iter()
            .map(|kind| browse(conn, &server, kind, patience.browse)),
    )
    .await;
    let mut seen = HashSet::new();
    let heard: Vec<Heard> = heard
        .into_iter()
        .flatten()
        .filter(|item| seen.insert((item.name.clone(), item.kind, item.domain.clone())))
        .take(MOST_NETWORK)
        .collect();
    let resolved = join_all(
        heard
            .iter()
            .map(|item| resolve(&server, item, patience.resolve)),
    )
    .await;
    Some(resolved.into_iter().flatten().collect())
}

async fn running(conn: &Connection) -> bool {
    let (Ok(bus), Ok(name)) = (DBusProxy::new(conn).await, BusName::try_from(SERVICE)) else {
        return false;
    };
    bus.name_has_owner(name).await.unwrap_or(false)
}

/// Listens for one type until avahi says it has said all it knows, or the time is up.
async fn browse(
    conn: &Connection,
    server: &Proxy<'_>,
    kind: ServiceKind,
    patience: Duration,
) -> Vec<Heard> {
    // The signals are asked for before the browser is made: avahi may send the first at once.
    let Ok(rule) = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .build()
    else {
        return vec![];
    };
    let Ok(mut signals) = MessageStream::for_match_rule(rule, conn, Some(QUEUED_SIGNALS)).await
    else {
        return vec![];
    };
    let arguments = (ANY, ANY, kind.service_type(), "", 0u32);
    let made = server.call::<_, _, OwnedObjectPath>("ServiceBrowserNew", &arguments);
    let Ok(Ok(path)) = timeout(patience, made).await else {
        return vec![];
    };
    let mut heard = Vec::new();
    let listen = async {
        while let Some(Ok(message)) = signals.next().await {
            if message.header().path().map(|p| p.as_str()) != Some(path.as_str()) {
                continue;
            }
            if !announcement(&message, kind, &mut heard) {
                break;
            }
        }
    };
    let _ = timeout(patience, listen).await;
    free(conn, &path).await;
    heard
}

/// Adds what a signal of a browser says. `false` when it is the end: all for now, or a failure.
fn announcement(message: &Message, kind: ServiceKind, heard: &mut Vec<Heard>) -> bool {
    let header = message.header();
    match header.member().map(|member| member.as_str()) {
        Some("ItemNew") => {
            let body = message
                .body()
                .deserialize::<(i32, i32, String, String, String, u32)>();
            if let Ok((interface, protocol, name, _, domain, _)) = body
                && name.len() <= MOST_NAME_BYTES
                && domain.len() <= MOST_NAME_BYTES
                && heard.len() < MOST_NETWORK
            {
                heard.push(Heard {
                    interface,
                    protocol,
                    name,
                    kind,
                    domain,
                });
            }
            true
        }
        Some("AllForNow" | "Failure") => false,
        _ => true,
    }
}

async fn free(conn: &Connection, path: &OwnedObjectPath) {
    if let Ok(browser) = Proxy::new(conn, SERVICE, path.as_ref(), BROWSER).await {
        let _: zbus::Result<()> = browser.call("Free", &()).await;
    }
}

type Resolved = (
    i32,
    i32,
    String,
    String,
    String,
    String,
    i32,
    String,
    u16,
    Vec<Vec<u8>>,
    u32,
);

/// Asks avahi for the host, the address, the port and the TXT record of one service. A service
/// that cannot be resolved in time, or has no port, is not listed.
async fn resolve(server: &Proxy<'_>, item: &Heard, patience: Duration) -> Option<NetworkPrinter> {
    let arguments = (
        item.interface,
        item.protocol,
        &item.name,
        item.kind.service_type(),
        &item.domain,
        ANY,
        0u32,
    );
    let call = server.call::<_, _, Resolved>("ResolveService", &arguments);
    let (_, _, _, _, _, host, _, address, port, records, _) =
        timeout(patience, call).await.ok()?.ok()?;
    if port == 0 {
        return None;
    }
    let txt = txt::parse(&records);
    let driverless =
        item.kind != ServiceKind::Lpd && !(txt.urf.is_empty() && txt.formats.is_empty());
    Some(NetworkPrinter {
        service: SafeText::new(&item.name, TEXT_WIDTH),
        kind: item.kind,
        host: txt::host(&host),
        address: txt::address(&address),
        port,
        resource: txt.resource,
        model: txt.model,
        note: txt.note,
        uuid: txt.uuid,
        formats: txt.formats,
        color: txt.color,
        duplex: txt.duplex,
        driverless,
    })
}

#[cfg(test)]
mod driverless_tests;
#[cfg(test)]
mod tests;
