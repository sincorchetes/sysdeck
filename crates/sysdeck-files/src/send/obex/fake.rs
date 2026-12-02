//! An OBEX service on a private bus, for the tests: it takes a file and, as the device's user
//! would, accepts it, refuses it or never answers.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use sysdeck_testutil::PrivateBus;
use zbus::{
    Connection, ObjectServer, OwnedObjectPath, OwnedVariant, interface,
    object_server::SignalEmitter,
};

pub(super) const SESSION: &str = "/org/bluez/obex/client/session0";
pub(super) const PHONE: &str = "AA:BB:CC:DD:EE:01";

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scenario {
    Accepts,
    Refuses,
    Silent,
    /// Starts, and then stops moving.
    Stalls,
}

pub(super) type Calls = Arc<Mutex<Vec<String>>>;

struct FakeClient {
    runtime: tokio::runtime::Handle,
    calls: Calls,
    scenario: Scenario,
}

#[interface(name = "org.bluez.obex.Client1")]
impl FakeClient {
    async fn create_session(
        &self,
        destination: String,
        arguments: HashMap<String, OwnedVariant>,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let target = arguments
            .get("Target")
            .and_then(|t| t.downcast_ref::<&str>().ok().map(str::to_owned));
        self.calls
            .lock()
            .unwrap()
            .push(format!("CreateSession {destination} {target:?}"));
        let push = FakePush {
            runtime: self.runtime.clone(),
            calls: self.calls.clone(),
            scenario: self.scenario,
            next: Mutex::new(0),
        };
        server.at(SESSION, push).await?;
        Ok(OwnedObjectPath::try_from(SESSION).unwrap())
    }

    async fn remove_session(
        &self,
        session: zbus::ObjectPath<'_>,
        #[zbus(object_server)] server: &ObjectServer,
    ) {
        self.calls
            .lock()
            .unwrap()
            .push(format!("RemoveSession {session}"));
        let _ = server.remove::<FakePush, _>(SESSION).await;
    }
}

struct FakePush {
    runtime: tokio::runtime::Handle,
    calls: Calls,
    scenario: Scenario,
    next: Mutex<u32>,
}

#[interface(name = "org.bluez.obex.ObjectPush1")]
impl FakePush {
    async fn send_file(
        &self,
        file: String,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> zbus::fdo::Result<(OwnedObjectPath, HashMap<String, OwnedVariant>)> {
        self.calls.lock().unwrap().push(format!("SendFile {file}"));
        let size = std::fs::metadata(&file).map_or(0, |m| m.len());
        let number = {
            let mut next = self.next.lock().unwrap();
            *next += 1;
            *next
        };
        let path = format!("{SESSION}/transfer{number}");
        let transfer = FakeTransfer {
            status: "queued".into(),
            size,
            transferred: 0,
            calls: self.calls.clone(),
        };
        server.at(path.as_str(), transfer).await?;
        let server = server.clone();
        let (scenario, at) = (self.scenario, path.clone());
        self.runtime
            .spawn(async move { drive(server, at, scenario, size).await });
        let first = HashMap::from([
            (
                "Status".to_owned(),
                OwnedVariant::try_from(zbus::Variant::from("queued")).unwrap(),
            ),
            (
                "Size".to_owned(),
                OwnedVariant::try_from(zbus::Variant::from(size)).unwrap(),
            ),
        ]);
        Ok((OwnedObjectPath::try_from(path).unwrap(), first))
    }
}

struct FakeTransfer {
    status: String,
    size: u64,
    transferred: u64,
    calls: Calls,
}

#[interface(name = "org.bluez.obex.Transfer1")]
impl FakeTransfer {
    #[zbus(property)]
    fn status(&self) -> String {
        self.status.clone()
    }

    #[zbus(property)]
    fn size(&self) -> u64 {
        self.size
    }

    #[zbus(property)]
    fn transferred(&self) -> u64 {
        self.transferred
    }

    fn cancel(&mut self) {
        self.calls.lock().unwrap().push("Cancel".into());
        self.status = "error".into();
    }
}

/// What the device does with a transfer, a little at a time.
async fn drive(server: ObjectServer, path: String, scenario: Scenario, size: u64) {
    if scenario == Scenario::Silent {
        return;
    }
    let steps: [(&str, u64); 3] = match scenario {
        Scenario::Refuses => [("error", 0), ("error", 0), ("error", 0)],
        Scenario::Stalls => [("active", 10), ("active", 10), ("active", 10)],
        _ => [("active", 0), ("active", size / 2), ("complete", size)],
    };
    for (status, transferred) in steps {
        tokio::time::sleep(Duration::from_millis(30)).await;
        let Ok(interface) = server.interface::<_, FakeTransfer>(path.as_str()).await else {
            return;
        };
        let mut transfer = interface.get_mut().await;
        transfer.status = status.into();
        transfer.transferred = transferred;
        let emitter: &SignalEmitter<'_> = interface.signal_emitter();
        let _ = transfer.status_changed(emitter).await;
        let _ = transfer.transferred_changed(emitter).await;
    }
}

pub(super) struct Fake {
    pub(super) _bus: PrivateBus,
    pub(super) _service: Connection,
    pub(super) client: Connection,
    pub(super) calls: Calls,
}

pub(super) async fn fake(scenario: Scenario) -> Fake {
    let bus = PrivateBus::start();
    let calls = Calls::default();
    let service = bus
        .builder()
        .name("org.bluez.obex")
        .serve_at(
            "/org/bluez/obex",
            FakeClient {
                runtime: tokio::runtime::Handle::current(),
                calls: calls.clone(),
                scenario,
            },
        )
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    Fake {
        _bus: bus,
        _service: service,
        client,
        calls,
    }
}
