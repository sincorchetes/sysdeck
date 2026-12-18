//! A fake avahi on a private bus: browsers that announce what they were given, and a resolver
//! that answers from a table. Dev-only (`cfg(test)`).

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, ObjectServer, OwnedObjectPath, fdo, interface};

pub const SERVICE: &str = "org.freedesktop.Avahi";
const BROWSER: &str = "org.freedesktop.Avahi.ServiceBrowser";

/// What one resolution answers.
#[derive(Clone)]
pub struct Answer {
    pub host: String,
    pub address: String,
    pub port: u16,
    pub txt: Vec<Vec<u8>>,
    /// How long the answer takes.
    pub delay: Duration,
}

impl Answer {
    pub fn new(host: &str, address: &str, port: u16, txt: &[&str]) -> Self {
        Self {
            host: host.into(),
            address: address.into(),
            port,
            txt: txt
                .iter()
                .map(|record| record.as_bytes().to_vec())
                .collect(),
            delay: Duration::ZERO,
        }
    }
}

/// What the browser of one type announces, and how it ends.
#[derive(Clone, Default)]
pub struct Announcement {
    /// `(service name, domain)` for each `ItemNew`.
    pub items: Vec<(String, String)>,
    /// Send `AllForNow` after them; without it the browser says nothing more.
    pub all_for_now: bool,
    /// Send `Failure` instead of `AllForNow`.
    pub failure: bool,
}

#[derive(Default)]
pub struct Script {
    /// By type (`_ipp._tcp`).
    pub browsers: HashMap<String, Announcement>,
    /// By name of the service.
    pub answers: HashMap<String, Answer>,
}

#[derive(Default)]
pub struct Seen {
    pub freed: Vec<String>,
    pub resolved: Vec<String>,
}

/// Zbus runs the methods on its own threads, where there is no tokio: the delays and the
/// signals go to the runtime of the test through its handle.
struct Server {
    handle: tokio::runtime::Handle,
    script: Arc<Script>,
    seen: Arc<Mutex<Seen>>,
    next: Mutex<u32>,
}

struct Browser {
    path: String,
    seen: Arc<Mutex<Seen>>,
}

#[interface(name = "org.freedesktop.Avahi.ServiceBrowser")]
impl Browser {
    fn free(&self) {
        self.seen.lock().unwrap().freed.push(self.path.clone());
    }
}

#[interface(name = "org.freedesktop.Avahi.Server")]
impl Server {
    #[allow(clippy::too_many_arguments)]
    async fn service_browser_new(
        &self,
        #[zbus(connection)] conn: &Connection,
        #[zbus(object_server)] server: &ObjectServer,
        interface: i32,
        protocol: i32,
        service_type: &str,
        _domain: &str,
        _flags: u32,
    ) -> fdo::Result<OwnedObjectPath> {
        // Every interface and every protocol is -1 for avahi; the real one answers nothing else
        // the way the panel wants it.
        if interface != -1 || protocol != -1 {
            return Err(fdo::Error::InvalidArgs("not every interface".into()));
        }
        let number = {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            *next
        };
        let path = format!("/Client0/ServiceBrowser{number}");
        let browser = Browser {
            path: service_type.to_owned(),
            seen: Arc::clone(&self.seen),
        };
        server.at(path.as_str(), browser).await?;
        let announcement = self.script.browsers.get(service_type).cloned();
        let (conn, signal_path, kind) = (conn.clone(), path.clone(), service_type.to_owned());
        self.handle.spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            announce(
                &conn,
                &signal_path,
                &kind,
                (interface, protocol),
                announcement,
            )
            .await;
        });
        Ok(OwnedObjectPath::try_from(path).unwrap())
    }

    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    async fn resolve_service(
        &self,
        interface: i32,
        protocol: i32,
        name: &str,
        service_type: &str,
        domain: &str,
        _aprotocol: i32,
        _flags: u32,
    ) -> fdo::Result<(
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
    )> {
        self.seen.lock().unwrap().resolved.push(name.to_owned());
        let Some(answer) = self.script.answers.get(name).cloned() else {
            return Err(fdo::Error::Failed("timeout".into()));
        };
        let delay = answer.delay;
        let _ = self
            .handle
            .spawn(async move { tokio::time::sleep(delay).await })
            .await;
        Ok((
            interface,
            protocol,
            name.to_owned(),
            service_type.to_owned(),
            domain.to_owned(),
            answer.host,
            0,
            answer.address,
            answer.port,
            answer.txt,
            0,
        ))
    }
}

async fn announce(
    conn: &Connection,
    path: &str,
    kind: &str,
    place: (i32, i32),
    announcement: Option<Announcement>,
) {
    let Some(announcement) = announcement else {
        return;
    };
    for (name, domain) in &announcement.items {
        let body = (place.0, place.1, name.as_str(), kind, domain.as_str(), 0u32);
        let _ = conn
            .emit_signal(None::<&str>, path, BROWSER, "ItemNew", &body)
            .await;
    }
    let end = if announcement.failure {
        Some(("Failure", "timeout"))
    } else {
        announcement.all_for_now.then_some(("AllForNow", ""))
    };
    match end {
        Some(("Failure", words)) => {
            let _ = conn
                .emit_signal(None::<&str>, path, BROWSER, "Failure", &words)
                .await;
        }
        Some(_) => {
            let _ = conn
                .emit_signal(None::<&str>, path, BROWSER, "AllForNow", &())
                .await;
        }
        None => {}
    }
}

/// Serves the fake as `org.freedesktop.Avahi`; keep the connection while it is needed.
pub async fn serve(bus: &PrivateBus, script: Script) -> (Connection, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let server = Server {
        handle: tokio::runtime::Handle::current(),
        script: Arc::new(script),
        seen: Arc::clone(&seen),
        next: Mutex::new(0),
    };
    let conn = bus
        .builder()
        .name(SERVICE)
        .serve_at("/", server)
        .build()
        .await
        .unwrap();
    (conn, seen)
}
