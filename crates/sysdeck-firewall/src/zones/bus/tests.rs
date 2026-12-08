//! The client against a fake firewalld on a private bus.

use std::sync::{Arc, Mutex};

use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, interface};

use super::*;

type Log = Arc<Mutex<Vec<String>>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.fedoraproject.FirewallD1")]
enum Fake {
    #[zbus(error)]
    ZBus(zbus::Error),
    Exception(String),
    NotAuthorizedException(String),
}

struct Main(Log);

#[interface(name = "org.fedoraproject.FirewallD1")]
impl Main {
    #[zbus(name = "getDefaultZone")]
    fn get_default_zone(&self) -> String {
        "public".into()
    }

    #[zbus(name = "listServices")]
    fn list_services(&self) -> Vec<String> {
        vec!["ssh".into(), "http".into(), "bad name".into()]
    }

    #[zbus(name = "setDefaultZone")]
    fn set_default_zone(&self, zone: &str) -> Result<(), Fake> {
        self.0.lock().unwrap().push(format!("default {zone}"));
        Err(Fake::Exception(format!("ZONE_ALREADY_SET: {zone}")))
    }
}

struct Zones_(Log);

#[interface(name = "org.fedoraproject.FirewallD1.zone")]
impl Zones_ {
    #[zbus(name = "getZones")]
    fn get_zones(&self) -> Vec<String> {
        vec!["public".into(), "home".into()]
    }

    #[zbus(name = "getActiveZones")]
    fn get_active_zones(&self) -> HashMap<String, HashMap<String, Vec<String>>> {
        let bound = HashMap::from([("interfaces".to_owned(), vec!["eth0\u{1b}".to_owned()])]);
        HashMap::from([("public".to_owned(), bound)])
    }

    #[zbus(name = "getServices")]
    fn get_services(&self, zone: &str) -> Result<Vec<String>, Fake> {
        if zone == "home" {
            return Err(Fake::NotAuthorizedException("no".into()));
        }
        Ok(vec!["ssh".into()])
    }

    #[zbus(name = "getPorts")]
    fn get_ports(&self, _zone: &str) -> Vec<Vec<String>> {
        vec![vec!["80".into(), "tcp".into()], vec!["junk".into()]]
    }

    #[zbus(name = "addPort")]
    fn add_port(&self, zone: &str, port: &str, protocol: &str, timeout: i32) -> String {
        let line = format!("run add {zone} {port}/{protocol} {timeout}");
        self.0.lock().unwrap().push(line);
        zone.into()
    }

    #[zbus(name = "removeService")]
    fn remove_service(&self, zone: &str, service: &str) -> Result<String, Fake> {
        self.0.lock().unwrap().push(format!("run remove {service}"));
        Err(Fake::Exception(format!("NOT_ENABLED: {zone}")))
    }
}

struct Config;

#[interface(name = "org.fedoraproject.FirewallD1.config")]
impl Config {
    #[zbus(name = "getZoneByName")]
    fn get_zone_by_name(&self, zone: &str) -> OwnedObjectPath {
        let base = if zone == "odd" {
            "/elsewhere"
        } else {
            CONFIG_PATH
        };
        OwnedObjectPath::try_from(format!("{base}/zone/0")).unwrap()
    }
}

struct SavedZone(Log);

#[interface(name = "org.fedoraproject.FirewallD1.config.zone")]
impl SavedZone {
    #[zbus(name = "addPort")]
    fn add_port(&self, port: &str, protocol: &str) {
        self.0
            .lock()
            .unwrap()
            .push(format!("save add {port}/{protocol}"));
    }

    #[zbus(name = "removeService")]
    fn remove_service(&self, service: &str) -> Result<(), Fake> {
        self.0
            .lock()
            .unwrap()
            .push(format!("save remove {service}"));
        Err(Fake::Exception("INVALID_SERVICE: broken".into()))
    }
}

async fn serve() -> (PrivateBus, Connection, Connection, Log) {
    let bus = PrivateBus::start();
    let log = Log::default();
    let server = bus
        .builder()
        .name(NAME)
        .serve_at(ROOT, Main(log.clone()))
        .serve_at(ROOT, Zones_(log.clone()))
        .serve_at(CONFIG_PATH, Config)
        .serve_at(format!("{CONFIG_PATH}/zone/0"), SavedZone(log.clone()))
        .build()
        .await
        .unwrap();
    let client = bus.connect().await;
    (bus, server, client, log)
}

fn port() -> Entry {
    Entry::Port(Port::parse("8000-8010/tcp").unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn zones_come_sorted_with_their_interfaces_cleaned() {
    let (_bus, _server, client, _log) = serve().await;
    let got = zones(&client).await.unwrap();
    assert_eq!(got.default, "public");
    assert_eq!(got.known_services, ["http", "ssh"]);
    let names: Vec<_> = got.zones.iter().map(|z| z.name.as_str()).collect();
    assert_eq!(names, ["home", "public"]);
    assert_eq!(got.zones[1].interfaces, ["eth0"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn contents_keep_only_what_can_be_understood_and_a_refusal_is_told() {
    let (_bus, _server, client, _log) = serve().await;
    let got = contents(&client, "public").await.unwrap();
    let shown: Vec<_> = got.iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["ssh", "80/tcp"]);
    assert_eq!(contents(&client, "home").await, Err(Failure::Denied));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_reaches_the_running_firewall_and_then_the_saved_one() {
    let (_bus, _server, client, log) = serve().await;
    let change = Change::Add {
        zone: "public".into(),
        entry: port(),
    };
    assert_eq!(apply(&client, &change).await, Ok(()));
    assert_eq!(
        *log.lock().unwrap(),
        ["run add public 8000-8010/tcp 0", "save add 8000-8010/tcp"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_already_so_is_fine_and_a_change_not_saved_is_told() {
    let (_bus, _server, client, log) = serve().await;
    let default = Change::SetDefault {
        zone: "home".into(),
    };
    assert_eq!(apply(&client, &default).await, Ok(()));
    let remove = Change::Remove {
        zone: "public".into(),
        entry: Entry::Service("ssh".into()),
    };
    let got = apply(&client, &remove).await;
    assert!(
        matches!(&got, Err(Failure::NotSaved(r)) if r.contains("broken")),
        "{got:?}"
    );
    assert_eq!(
        *log.lock().unwrap(),
        ["default home", "run remove ssh", "save remove ssh"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_zone_object_outside_firewalld_is_never_called() {
    let (_bus, _server, client, log) = serve().await;
    let change = Change::Add {
        zone: "odd".into(),
        entry: port(),
    };
    assert!(matches!(
        apply(&client, &change).await,
        Err(Failure::NotSaved(_))
    ));
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_firewalld_it_is_unavailable() {
    let bus = PrivateBus::start();
    assert_eq!(zones(&bus.connect().await).await, Err(Failure::Unavailable));
}
