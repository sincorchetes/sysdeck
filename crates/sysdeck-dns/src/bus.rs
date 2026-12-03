//! The conversation with `systemd-resolved` over the system bus.
//!
//! Reading and looking up need no privilege. Emptying the cache and resetting the statistics are
//! asked of polkit by `systemd-resolved` itself (`org.freedesktop.resolve1.*`), and only from a key
//! press, which sets the flag that lets polkit ask for the password.

use std::{net::IpAddr, path::PathBuf};

use zbus::{Connection, Proxy, proxy::MethodFlags};

use crate::{
    links,
    model::{
        Answer, Cache, Dnssec, Domain, Link, MAX_ANSWERS, MAX_DOMAINS, MAX_SERVERS, Query, Server,
        Snapshot, Source, address, clean,
    },
};

const SERVICE: &str = "org.freedesktop.resolve1";
const PATH: &str = "/org/freedesktop/resolve1";
const MANAGER: &str = "org.freedesktop.resolve1.Manager";

const AF_INET: i32 = 2;
const AF_INET6: i32 = 10;

/// An address as the bus gives it: interface, family and bytes.
type Wire = (i32, i32, Vec<u8>);

/// What the user can ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Read everything again.
    Refresh,
    Lookup(Query),
    /// Empty the caches of `systemd-resolved`.
    Flush,
    ResetStatistics,
}

impl Command {
    /// Whether the state is read again once it is done.
    pub fn rereads(&self) -> bool {
        matches!(self, Command::Flush | Command::ResetStatistics)
    }
}

/// What a command comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Answer(Answer),
}

#[derive(Clone)]
pub struct Resolver {
    connection: Connection,
    /// Where `/sys` is, for the names of the interfaces.
    root: PathBuf,
}

impl Resolver {
    pub fn new(connection: Connection) -> Self {
        Self::reading(connection, "/".into())
    }

    pub fn reading(connection: Connection, root: PathBuf) -> Self {
        Self { connection, root }
    }

    async fn proxy(&self) -> zbus::Result<Proxy<'_>> {
        Proxy::new(&self.connection, SERVICE, PATH, MANAGER).await
    }

    /// Everything, read now. It fails only when `systemd-resolved` does not answer.
    pub async fn snapshot(&self) -> Result<Snapshot, String> {
        let p = self.proxy().await.map_err(|e| describe(&e))?;
        let mode: String = p
            .get_property("ResolvConfMode")
            .await
            .map_err(|e| describe(&e))?;
        let text =
            async |name: &str| clean(&p.get_property::<String>(name).await.unwrap_or_default());
        let wires = async |name: &str| p.get_property::<Vec<Wire>>(name).await.unwrap_or_default();
        let domains: Vec<(i32, String, bool)> = p.get_property("Domains").await.unwrap_or_default();
        let (size, hits, misses) = p
            .get_property::<(u64, u64, u64)>("CacheStatistics")
            .await
            .unwrap_or_default();
        let (secure, insecure, bogus, indeterminate) = p
            .get_property::<(u64, u64, u64, u64)>("DNSSECStatistics")
            .await
            .unwrap_or_default();
        let current: Option<Wire> = p.get_property("CurrentDNSServer").await.ok();
        Ok(Snapshot {
            mode: clean(&mode),
            stub: text("DNSStubListener").await,
            dnssec: text("DNSSEC").await,
            over_tls: text("DNSOverTLS").await,
            llmnr: text("LLMNR").await,
            mdns: text("MulticastDNS").await,
            current: current.and_then(server),
            servers: wires("DNS")
                .await
                .into_iter()
                .filter_map(server)
                .take(MAX_SERVERS)
                .collect(),
            fallback: wires("FallbackDNS")
                .await
                .into_iter()
                .filter_map(|w| address(&w.2))
                .take(MAX_SERVERS)
                .collect(),
            domains: domains
                .into_iter()
                .take(MAX_DOMAINS)
                .map(|(index, name, route_only)| Domain {
                    link: Link::of(index),
                    name: clean(&name),
                    route_only,
                })
                .collect(),
            cache: Cache { size, hits, misses },
            transactions: p
                .get_property::<(u64, u64)>("TransactionStatistics")
                .await
                .unwrap_or_default(),
            dnssec_verdicts: Dnssec {
                secure,
                insecure,
                bogus,
                indeterminate,
            },
            names: links::names(&self.root),
        })
    }

    /// Looks up a name or an address through `systemd-resolved`, the way the programs of the
    /// machine do (its cache, its servers, its search domains).
    pub async fn lookup(&self, query: &Query) -> Result<Answer, String> {
        let p = self.proxy().await.map_err(|e| describe(&e))?;
        match query {
            Query::Name(name) => {
                let body = (0_i32, name.as_str(), 0_i32, 0_u64);
                let (addresses, canonical, flags): (Vec<Wire>, String, u64) = p
                    .call_with_flags("ResolveHostname", MethodFlags::empty(), &body)
                    .await
                    .map_err(|e| describe(&e))?
                    .ok_or_else(|| "no answer".to_owned())?;
                Ok(Answer {
                    query: query.clone(),
                    results: addresses
                        .into_iter()
                        .filter_map(|w| address(&w.2))
                        .take(MAX_ANSWERS)
                        .map(|a| a.to_string())
                        .collect(),
                    canonical: Some(clean(&canonical)).filter(|c| c != name),
                    from: Source::of(flags),
                })
            }
            Query::Address(ip) => {
                let (family, bytes) = match ip {
                    IpAddr::V4(a) => (AF_INET, a.octets().to_vec()),
                    IpAddr::V6(a) => (AF_INET6, a.octets().to_vec()),
                };
                let (names, flags): (Vec<(i32, String)>, u64) = p
                    .call_with_flags(
                        "ResolveAddress",
                        MethodFlags::empty(),
                        &(0_i32, family, bytes, 0_u64),
                    )
                    .await
                    .map_err(|e| describe(&e))?
                    .ok_or_else(|| "no answer".to_owned())?;
                Ok(Answer {
                    query: query.clone(),
                    results: names
                        .into_iter()
                        .take(MAX_ANSWERS)
                        .map(|(_, n)| clean(&n))
                        .collect(),
                    canonical: None,
                    from: Source::of(flags),
                })
            }
        }
    }

    /// A call with no answer, from a key press (so polkit may ask for the password).
    async fn call(&self, method: &str) -> Result<(), String> {
        let p = self.proxy().await.map_err(|e| describe(&e))?;
        p.call_with_flags::<_, _, ()>(method, MethodFlags::ALLOW_INTERACTIVE_AUTH, &())
            .await
            .map(|_| ())
            .map_err(|e| describe(&e))
    }

    /// Carries out a command. The error is a sentence for the user.
    pub async fn run(&self, command: &Command) -> Result<Outcome, String> {
        match command {
            Command::Refresh => Ok(Outcome::Done),
            Command::Lookup(query) => self.lookup(query).await.map(Outcome::Answer),
            Command::Flush => self.call("FlushCaches").await.map(|()| Outcome::Done),
            Command::ResetStatistics => self.call("ResetStatistics").await.map(|()| Outcome::Done),
        }
    }
}

/// A server from the bus, if its address is one.
fn server(wire: Wire) -> Option<Server> {
    Some(Server {
        link: Link::of(wire.0),
        address: address(&wire.2)?,
    })
}

/// The reason `systemd-resolved` or polkit gave, or the name of its error when it gave none.
pub fn describe(error: &zbus::Error) -> String {
    use zbus::DBusError;
    match error {
        zbus::Error::MethodError(name, message, _) => match message {
            Some(text) if !text.is_empty() => clean(text),
            _ => name.rsplit('.').next().unwrap_or(name.as_str()).to_owned(),
        },
        zbus::Error::FDO(e)
            if matches!(
                **e,
                zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
            ) =>
        {
            "systemd-resolved is not running".to_owned()
        }
        zbus::Error::FDO(e) => match e.description() {
            Some(reason) if !reason.is_empty() => clean(reason),
            _ => e.name().rsplit('.').next().unwrap_or_default().to_owned(),
        },
        other => clean(&other.to_string()),
    }
}

#[cfg(test)]
mod tests;
