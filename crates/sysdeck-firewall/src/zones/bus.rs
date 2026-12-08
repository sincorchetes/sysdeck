//! firewalld over D-Bus. firewalld asks polkit itself, and lets it prompt whatever the
//! caller says: only the reads of [`zones`] are free of a password, so everything else here
//! is called from a key press alone.

use std::collections::HashMap;

use zbus::{Connection, OwnedObjectPath, Proxy, fdo};

use super::model::{
    Change, Entry, MAX_ENTRIES, MAX_SERVICES, MAX_ZONES, Port, Zone, Zones, plain_name, plain_names,
};

const NAME: &str = "org.fedoraproject.FirewallD1";
const ROOT: &str = "/org/fedoraproject/FirewallD1";
const ZONE: &str = "org.fedoraproject.FirewallD1.zone";
const CONFIG: &str = "org.fedoraproject.FirewallD1.config";
const CONFIG_PATH: &str = "/org/fedoraproject/FirewallD1/config";
const CONFIG_ZONE: &str = "org.fedoraproject.FirewallD1.config.zone";
const CONFIG_ZONE_PATHS: &str = "/org/fedoraproject/FirewallD1/config/zone/";

/// Why firewalld did not do what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// Polkit refused, or the user canceled the password prompt.
    Denied,
    /// firewalld is not on the bus.
    Unavailable,
    /// The running firewall changed but the saved configuration did not.
    NotSaved(String),
    Other(String),
}

type Reply<T> = Result<T, Failure>;

fn failure(error: zbus::Error) -> Failure {
    match &error {
        zbus::Error::MethodError(name, ..) if name.ends_with(".NotAuthorizedException") => {
            Failure::Denied
        }
        zbus::Error::FDO(e) if matches!(**e, fdo::Error::ServiceUnknown(_)) => Failure::Unavailable,
        zbus::Error::MethodError(name, ..) if name.ends_with(".ServiceUnknown") => {
            Failure::Unavailable
        }
        _ => Failure::Other(
            error
                .to_string()
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect(),
        ),
    }
}

/// firewalld refuses to add what is there or remove what is not; that side is already right.
fn already_so(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(_, Some(text), _)
        if ["ALREADY_ENABLED", "NOT_ENABLED", "ALREADY_SET", "ZONE_ALREADY_SET"].iter().any(|c| text.starts_with(c)))
}

async fn proxy<'a>(conn: &Connection, path: &'a str, interface: &'a str) -> Reply<Proxy<'a>> {
    Proxy::new(conn, NAME, path, interface)
        .await
        .map_err(failure)
}

/// The zones, their interfaces and the known services. Needs no password.
pub async fn zones(conn: &Connection) -> Reply<Zones> {
    let main = proxy(conn, ROOT, NAME).await?;
    let zone = proxy(conn, ROOT, ZONE).await?;
    let default: String = main.call("getDefaultZone", &()).await.map_err(failure)?;
    let names: Vec<String> = zone.call("getZones", &()).await.map_err(failure)?;
    let mut active: HashMap<String, HashMap<String, Vec<String>>> =
        zone.call("getActiveZones", &()).await.map_err(failure)?;
    let services: Vec<String> = main.call("listServices", &()).await.map_err(failure)?;
    let zones = plain_names(names, MAX_ZONES)
        .into_iter()
        .map(|name| {
            let mut bound = active.remove(&name).unwrap_or_default();
            let mut take = |key| plain_or_address(bound.remove(key).unwrap_or_default());
            Zone {
                interfaces: take("interfaces"),
                sources: take("sources"),
                name,
            }
        })
        .collect();
    Ok(Zones {
        default: if plain_name(&default) {
            default
        } else {
            String::new()
        },
        zones,
        known_services: plain_names(services, MAX_SERVICES),
    })
}

/// Interfaces and sources are only shown: control characters are dropped.
fn plain_or_address(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .take(MAX_ENTRIES)
        .map(|v| v.chars().filter(|c| !c.is_control()).take(64).collect())
        .collect()
}

/// What a zone lets in. firewalld asks for a password for this.
pub async fn contents(conn: &Connection, name: &str) -> Reply<Vec<Entry>> {
    let zone = proxy(conn, ROOT, ZONE).await?;
    let services: Vec<String> = zone.call("getServices", &(name,)).await.map_err(failure)?;
    let ports: Vec<Vec<String>> = zone.call("getPorts", &(name,)).await.map_err(failure)?;
    let services = plain_names(services, MAX_ENTRIES)
        .into_iter()
        .map(Entry::Service);
    let ports = ports
        .iter()
        .take(MAX_ENTRIES)
        .filter_map(|p| match p.as_slice() {
            [range, protocol] => Port::parse(&format!("{range}/{protocol}")),
            _ => None,
        })
        .map(Entry::Port);
    Ok(services.chain(ports).collect())
}

/// Makes a change in the running firewall and in its saved configuration.
pub async fn apply(conn: &Connection, change: &Change) -> Reply<()> {
    match change {
        Change::SetDefault { zone } => {
            let main = proxy(conn, ROOT, NAME).await?;
            let done: zbus::Result<()> = main.call("setDefaultZone", &(zone,)).await;
            ignore_done(done).map_err(failure)
        }
        Change::Add { zone, entry } => both(conn, zone, entry, "add").await,
        Change::Remove { zone, entry } => both(conn, zone, entry, "remove").await,
    }
}

async fn both(conn: &Connection, zone: &str, entry: &Entry, verb: &str) -> Reply<()> {
    let runtime = proxy(conn, ROOT, ZONE).await?;
    ignore_done(call_runtime(&runtime, zone, entry, verb).await).map_err(failure)?;
    save(conn, zone, entry, verb).await.map_err(|e| match e {
        Failure::Other(reason) => Failure::NotSaved(reason),
        Failure::Denied => Failure::NotSaved("not authorized".into()),
        other => other,
    })
}

async fn call_runtime(
    proxy: &Proxy<'_>,
    zone: &str,
    entry: &Entry,
    verb: &str,
) -> zbus::Result<String> {
    // The last argument of an addition is a timeout in seconds; 0 is none.
    match (entry, verb) {
        (Entry::Service(s), "add") => proxy.call("addService", &(zone, s, 0_i32)).await,
        (Entry::Service(s), _) => proxy.call("removeService", &(zone, s)).await,
        (Entry::Port(p), "add") => {
            let args = (zone, p.range(), p.protocol(), 0_i32);
            proxy.call("addPort", &args).await
        }
        (Entry::Port(p), _) => {
            proxy
                .call("removePort", &(zone, p.range(), p.protocol()))
                .await
        }
    }
}

async fn save(conn: &Connection, zone: &str, entry: &Entry, verb: &str) -> Reply<()> {
    let config = proxy(conn, CONFIG_PATH, CONFIG).await?;
    let path: OwnedObjectPath = config
        .call("getZoneByName", &(zone,))
        .await
        .map_err(failure)?;
    if !path.as_str().starts_with(CONFIG_ZONE_PATHS) {
        return Err(Failure::Other("unexpected zone object".into()));
    }
    let saved = proxy(conn, path.as_str(), CONFIG_ZONE).await?;
    let done: zbus::Result<()> = match (entry, verb) {
        (Entry::Service(s), "add") => saved.call("addService", &(s,)).await,
        (Entry::Service(s), _) => saved.call("removeService", &(s,)).await,
        (Entry::Port(p), "add") => saved.call("addPort", &(p.range(), p.protocol())).await,
        (Entry::Port(p), _) => saved.call("removePort", &(p.range(), p.protocol())).await,
    };
    ignore_done(done).map_err(failure)
}

fn ignore_done<T>(result: zbus::Result<T>) -> zbus::Result<()> {
    match result {
        Err(e) if !already_so(&e) => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
