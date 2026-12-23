//! systemd on the private bus: which unit runs a process, and what is restarted or stopped.

use zbus::{fdo, interface};

use super::{Calls, Fake, Machine};

/// systemd as the panel sees it: it knows which unit runs process 1491, and writes down what it
/// is asked to restart or stop.
struct FakeManager {
    calls: Calls,
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeManager {
    #[zbus(name = "GetUnitByPID")]
    fn get_unit_by_pid(&self, pid: u32) -> fdo::Result<zbus::OwnedObjectPath> {
        if pid == 1491 {
            Ok(
                zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/unit/scx_2eservice")
                    .unwrap(),
            )
        } else {
            Err(fdo::Error::Failed("no unit".into()))
        }
    }

    fn restart_unit(&self, name: String, _mode: String) -> zbus::OwnedObjectPath {
        self.calls
            .lock()
            .unwrap()
            .push(format!("RestartUnit {name}"));
        zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap()
    }

    fn stop_unit(&self, name: String, _mode: String) -> zbus::OwnedObjectPath {
        self.calls.lock().unwrap().push(format!("StopUnit {name}"));
        zbus::OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/2").unwrap()
    }
}

struct FakeUnit;

#[interface(name = "org.freedesktop.systemd1.Unit")]
impl FakeUnit {
    #[zbus(property)]
    fn id(&self) -> String {
        "scx.service".into()
    }
}

impl Fake {
    /// Puts systemd on the bus too.
    pub async fn with_systemd(machine: Machine) -> Self {
        let fake = Self::start(machine).await;
        fake._server
            .request_name("org.freedesktop.systemd1")
            .await
            .unwrap();
        let objects = fake._server.object_server();
        objects
            .at(
                "/org/freedesktop/systemd1",
                FakeManager {
                    calls: fake.calls.clone(),
                },
            )
            .await
            .unwrap();
        objects
            .at("/org/freedesktop/systemd1/unit/scx_2eservice", FakeUnit)
            .await
            .unwrap();
        fake
    }
}
