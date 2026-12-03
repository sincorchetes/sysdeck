//! What the panel asks of systemd. The panel only knows this trait, so the bus can be replaced
//! by a fake in the tests.

use futures_util::future::BoxFuture;
use sysdeck_core::{
    dbus::{UnitAction, ZbusSystemd},
    unit_file::NewUnit,
    units::Enablement,
};
use tokio::sync::OnceCell;

use rust_i18n::t;

use crate::{check, files::UnitDir, model::Snapshot};

pub trait Systemd: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>>;
    fn control(
        &self,
        unit: &str,
        action: UnitAction,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>>;
    fn enablement(
        &self,
        unit: &str,
        change: Enablement,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>>;
    /// Makes a unit file for the user's own manager, has it read, and, when asked, enables it and
    /// starts it. The answer says where the file is.
    fn create(&self, unit: NewUnit, start: bool) -> BoxFuture<'_, Result<String, String>>;
}

/// systemd on the system bus and the user's own on the session bus. The connections are made the
/// first time they are needed.
#[derive(Default)]
pub struct Bus {
    system: OnceCell<ZbusSystemd>,
    user: OnceCell<ZbusSystemd>,
}

impl Bus {
    async fn client(&self, user: bool) -> Result<&ZbusSystemd, String> {
        let connected = if user {
            self.user.get_or_try_init(ZbusSystemd::session).await
        } else {
            self.system.get_or_try_init(ZbusSystemd::system).await
        };
        connected.map_err(|e| e.to_string())
    }

    async fn read_one(&self, user: bool) -> Result<Snapshot, String> {
        let client = self.client(user).await?;
        let mut services = client.list_services().await.map_err(|e| e.to_string())?;
        // Timers and targets are a bonus: a failure to read them leaves the services in place.
        let mut timers = client.list_timers().await.unwrap_or_default();
        let targets = client.targets().await.ok();
        services.iter_mut().for_each(|s| s.user = user);
        timers.iter_mut().for_each(|t| t.user = user);
        let (system, user_targets) = if user {
            (None, targets)
        } else {
            (targets, None)
        };
        Ok(Snapshot {
            services,
            timers,
            system,
            user: user_targets,
        })
    }
}

impl Systemd for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, String>> {
        Box::pin(async move {
            let (system, user) = (self.read_one(false).await, self.read_one(true).await);
            match (system, user) {
                (Err(reason), Err(_)) => Err(reason),
                (system, user) => {
                    let (mut all, other) = (system.unwrap_or_default(), user.unwrap_or_default());
                    all.services.extend(other.services);
                    all.timers.extend(other.timers);
                    all.user = other.user;
                    Ok(all)
                }
            }
        })
    }

    fn control(
        &self,
        unit: &str,
        action: UnitAction,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .control(&unit, action, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn enablement(
        &self,
        unit: &str,
        change: Enablement,
        user: bool,
    ) -> BoxFuture<'_, Result<(), String>> {
        let unit = unit.to_owned();
        Box::pin(async move {
            let client = self.client(user).await?;
            client
                .set_enablement(&unit, change, true)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn create(&self, unit: NewUnit, start: bool) -> BoxFuture<'_, Result<String, String>> {
        Box::pin(async move {
            let dir = UnitDir::of_user()?;
            let client = self.client(true).await?;
            make_unit(client, &dir, unit, start).await
        })
    }
}

/// Makes the unit: checked, written, read by systemd, taken away again if systemd does not take
/// it, and only then enabled and started if asked. The answer says where the file is.
pub(crate) async fn make_unit(
    client: &ZbusSystemd,
    dir: &UnitDir,
    unit: NewUnit,
    start: bool,
) -> Result<String, String> {
    unit.check().map_err(|e| e.to_string())?;
    check::host(&unit, dir).map_err(|p| p.text)?;
    let name = unit.file_name();
    let path = dir.write(&name, &unit.render())?;
    if let Some(reason) = accepted(client, &name).await? {
        // The file was made a moment ago by this call, so it is this call's to take away.
        dir.remove(&name)?;
        client.reload(true).await.map_err(|e| e.to_string())?;
        return Err(t!("check_refused", file = name, reason = reason).into_owned());
    }
    if start {
        if unit.installs() {
            client
                .set_enablement(&name, Enablement::Enable, true)
                .await
                .map_err(|e| e.to_string())?;
        }
        client.start(&name, true).await.map_err(|e| e.to_string())?;
    }
    Ok(path.display().to_string())
}

/// Has systemd read the new file and say whether it took it: after a reload, why it did not.
async fn accepted(client: &ZbusSystemd, name: &str) -> Result<Option<String>, String> {
    client.reload(true).await.map_err(|e| e.to_string())?;
    client.load_problem(name).await.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a machine with systemd the real services are read; elsewhere there is nothing to check.
    #[tokio::test]
    async fn the_real_systemd_is_read_when_there_is_one() {
        if !std::path::Path::new("/run/systemd/system").exists() {
            return;
        }
        let snapshot = Bus::default().read().await.expect("systemd answers");
        assert!(
            snapshot
                .services
                .iter()
                .any(|s| s.name.ends_with(".service") && !s.user)
        );
        assert!(snapshot.timers.iter().all(|t| t.name.ends_with(".timer")));
        assert!(snapshot.system.is_some_and(|t| !t.default.is_empty()));
    }
}

#[cfg(test)]
mod make_tests {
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
}
