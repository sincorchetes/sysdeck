use std::sync::{Arc, Mutex};

use sysdeck_core::unit_file::{Kind, Restart, ServiceSpec};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, interface};

use super::*;

type Calls = Arc<Mutex<Vec<String>>>;

struct Manager(Calls);

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl Manager {
    fn reload(&self) {
        self.0.lock().unwrap().push("Reload".into());
    }

    fn load_unit(&self, name: String) -> OwnedObjectPath {
        self.0.lock().unwrap().push(format!("LoadUnit {name}"));
        let leaf = if name.starts_with("bad") {
            "bad"
        } else {
            "good"
        };
        OwnedObjectPath::try_from(format!("/org/freedesktop/systemd1/unit/{leaf}")).unwrap()
    }

    fn enable_unit_files(
        &self,
        names: Vec<String>,
        _runtime: bool,
        _force: bool,
    ) -> (bool, Vec<(String, String, String)>) {
        self.0
            .lock()
            .unwrap()
            .push(format!("Enable {}", names.join(",")));
        (true, vec![])
    }

    fn start_unit(&self, name: String, _mode: String) -> OwnedObjectPath {
        self.0.lock().unwrap().push(format!("Start {name}"));
        OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap()
    }
}

struct Unit(&'static str, &'static str);

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl Unit {
    #[zbus(property, name = "LoadState")]
    fn load_state(&self) -> String {
        self.0.into()
    }

    #[zbus(property, name = "LoadError")]
    fn load_error(&self) -> (String, String) {
        (String::new(), self.1.into())
    }
}

async fn rig() -> (
    PrivateBus,
    zbus::Connection,
    ZbusSystemd,
    Calls,
    std::path::PathBuf,
) {
    let calls = Calls::default();
    let bus = PrivateBus::start();
    let server = bus
        .builder()
        .name("org.freedesktop.systemd1")
        .serve_at("/org/freedesktop/systemd1", Manager(calls.clone()))
        .serve_at("/org/freedesktop/systemd1/unit/good", Unit("loaded", ""))
        .serve_at(
            "/org/freedesktop/systemd1/unit/bad",
            Unit("bad-setting", "Service lacks ExecStart="),
        )
        .build()
        .await
        .unwrap();
    let client = ZbusSystemd::new(bus.connect().await);
    let dir = std::env::temp_dir().join(format!(
        "sysdeck-make-{}-{}",
        std::process::id(),
        calls.as_ref() as *const _ as usize
    ));
    (bus, server, client, calls, dir)
}

fn service(name: &str) -> NewUnit {
    NewUnit::Service(ServiceSpec {
        name: name.into(),
        description: "d".into(),
        command: "/bin/sh -c true".into(),
        kind: Kind::Oneshot,
        restart: Restart::No,
        working_dir: String::new(),
        target: Default::default(),
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_systemd_takes_stays_and_is_enabled_and_started() {
    let (_bus, _server, client, calls, dir) = rig().await;
    let units = UnitDir::at(&dir);
    let path = make_unit(&client, &units, service("good-one"), true)
        .await
        .unwrap();
    assert!(std::path::Path::new(&path).exists());
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "Reload",
            "LoadUnit good-one.service",
            "Enable good-one.service",
            "Reload",
            "Start good-one.service"
        ]
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_systemd_refuses_is_taken_away_again_and_never_started() {
    let (_bus, _server, client, calls, dir) = rig().await;
    let units = UnitDir::at(&dir);
    let error = make_unit(&client, &units, service("bad-one"), true)
        .await
        .unwrap_err();
    assert!(
        error.contains("lacks ExecStart") && error.contains("removed"),
        "{error}"
    );
    assert!(!units.has("bad-one.service"), "the file is gone");
    let seen = calls.lock().unwrap().clone();
    assert!(
        seen.iter()
            .all(|c| !c.starts_with("Enable") && !c.starts_with("Start")),
        "{seen:?}"
    );
    assert_eq!(
        seen.iter().filter(|c| *c == "Reload").count(),
        2,
        "read again once it was gone"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_written_when_the_unit_does_not_pass_the_checks() {
    let (_bus, _server, client, calls, dir) = rig().await;
    let units = UnitDir::at(&dir);
    let mut missing = service("odd");
    if let NewUnit::Service(spec) = &mut missing {
        spec.command = "/no/such/program".into();
    }
    assert!(make_unit(&client, &units, missing, true).await.is_err());
    assert!(!dir.exists() && calls.lock().unwrap().is_empty());
}
