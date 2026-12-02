//! The email portal on a private bus, for the tests: it writes down what it was asked and
//! answers, after a moment, as the user would (opened, gave up) or not at all.

use std::{
    collections::HashMap,
    os::fd::AsRawFd,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use zbus::{Connection, Fd, OwnedObjectPath, OwnedVariant, interface, message::Header};

/// What the portal was asked for.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Seen {
    pub(super) to: Option<Vec<String>>,
    pub(super) cc: Option<Vec<String>>,
    pub(super) bcc: Option<Vec<String>>,
    pub(super) subject: String,
    pub(super) body: String,
    /// What each attached file held.
    pub(super) attachments: Vec<String>,
}

/// What the portal answers: `None` is nothing at all.
pub(super) type Answer = Option<u32>;

struct FakePortal {
    seen: Arc<Mutex<Vec<Seen>>>,
    answer: Answer,
    runtime: tokio::runtime::Handle,
}

#[interface(name = "org.freedesktop.portal.Email")]
impl FakePortal {
    async fn compose_email(
        &self,
        _window: String,
        options: HashMap<String, OwnedVariant>,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let text = |name: &str| {
            options
                .get(name)
                .and_then(|v| v.downcast_ref::<&str>().ok().map(str::to_owned))
        };
        let list = |name: &str| {
            options
                .get(name)
                .and_then(|v| v.try_clone().ok())
                .and_then(|v| Vec::<String>::try_from(v).ok())
        };
        let fds: Vec<Fd<'_>> = options
            .get("attachment_fds")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| Vec::<Fd<'_>>::try_from(v).ok())
            .unwrap_or_default();
        self.seen.lock().unwrap().push(Seen {
            to: list("addresses"),
            cc: list("cc"),
            bcc: list("bcc"),
            subject: text("subject").unwrap_or_default(),
            body: text("body").unwrap_or_default(),
            attachments: fds
                .iter()
                .map(|fd| {
                    std::fs::read_to_string(format!("/proc/self/fd/{}", fd.as_raw_fd()))
                        .unwrap_or_default()
                })
                .collect(),
        });
        let sender = header
            .sender()
            .map(|s| s.as_str().trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let token = text("handle_token").unwrap_or_default();
        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        if let Some(code) = self.answer {
            let (connection, at) = (connection.clone(), path.clone());
            self.runtime.spawn(async move {
                tokio::time::sleep(Duration::from_millis(30)).await;
                let results = HashMap::<String, OwnedVariant>::new();
                let _ = connection
                    .emit_signal(
                        None::<&str>,
                        at,
                        "org.freedesktop.portal.Request",
                        "Response",
                        &(code, results),
                    )
                    .await;
            });
        }
        Ok(OwnedObjectPath::try_from(path).unwrap())
    }
}

pub(super) struct Fake {
    _bus: PrivateBus,
    _service: Connection,
    pub(super) client: Connection,
    pub(super) seen: Arc<Mutex<Vec<Seen>>>,
}

pub(super) async fn fake(answer: Answer) -> Fake {
    let bus = PrivateBus::start();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let portal = FakePortal {
        seen: seen.clone(),
        answer,
        runtime: tokio::runtime::Handle::current(),
    };
    let service = bus
        .builder()
        .name("org.freedesktop.portal.Desktop")
        .serve_at("/org/freedesktop/portal/desktop", portal)
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Fake {
        _bus: bus,
        _service: service,
        client,
        seen,
    }
}
