//! Private-bus integration test for `org.freedesktop.systemd1.Manager` `StartTransientUnit`
//! (`app.slice`, `ExecStart` `a(sasb)` argv without shell/fork), `ListUnits`, `StopUnit`, and
//! `config.toml` favorites persistence.

use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::{Arc, Mutex},
};

use sysdeck_core::{config::Store, favorite_app::FavoriteApp};
use sysdeck_testutil::PrivateBus;
use zbus::{OwnedObjectPath, OwnedVariant, interface};

use super::{
    bus::{PATH, SERVICE},
    *,
};

type Prop = (String, OwnedVariant);
type AuxUnit = (String, Vec<Prop>);
type Listed = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

struct FakeSystemdUser {
    units: Arc<Mutex<Vec<(String, String)>>>,
    calls: Arc<Mutex<Vec<String>>>,
}

#[interface(name = "org.freedesktop.systemd1.Manager")]
impl FakeSystemdUser {
    fn list_units(&self) -> Vec<Listed> {
        let p = OwnedObjectPath::try_from("/org/freedesktop/systemd1/unit/test").unwrap();
        let j = OwnedObjectPath::try_from("/").unwrap();
        self.units
            .lock()
            .unwrap()
            .iter()
            .map(|(u, desc)| {
                (
                    u.clone(),
                    desc.clone(),
                    "loaded".into(),
                    "active".into(),
                    "running".into(),
                    String::new(),
                    p.clone(),
                    0,
                    String::new(),
                    j.clone(),
                )
            })
            .collect()
    }

    fn start_transient_unit(
        &self,
        name: String,
        mode: String,
        props: Vec<Prop>,
        _aux: Vec<AuxUnit>,
    ) -> OwnedObjectPath {
        let mut slice = String::new();
        let mut desc = String::new();
        let mut exec_bin = String::new();
        let mut exec_argv = Vec::<String>::new();
        let mut environment = String::new();
        for (k, v) in props {
            match k.as_str() {
                "Environment" => environment = Vec::<String>::try_from(v).unwrap().join(" "),
                "Slice" => slice = String::try_from(v).unwrap(),
                "Description" => desc = String::try_from(v).unwrap(),
                "ExecStart" => {
                    let rows: Vec<(String, Vec<String>, bool)> = Vec::try_from(v).unwrap();
                    exec_bin = rows[0].0.clone();
                    exec_argv = rows[0].1.clone();
                }
                _ => {}
            }
        }
        self.units.lock().unwrap().push((name.clone(), desc));
        self.calls.lock().unwrap().push(format!(
            "start mode={mode} slice={slice} bin={exec_bin} argc={}",
            exec_argv.len()
        ));
        if !environment.is_empty() {
            self.calls
                .lock()
                .unwrap()
                .push(format!("env {environment}"));
        }
        OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/1").unwrap()
    }

    fn stop_unit(&self, name: String, mode: String) -> OwnedObjectPath {
        self.units.lock().unwrap().retain(|(u, _)| u != &name);
        self.calls
            .lock()
            .unwrap()
            .push(format!("stop {name} {mode}"));
        OwnedObjectPath::try_from("/org/freedesktop/systemd1/job/2").unwrap()
    }

    fn reset_failed_unit(&self, name: String) {
        self.calls.lock().unwrap().push(format!("reset {name}"));
    }
}

#[tokio::test]
async fn transient_unit_launches_in_app_slice_with_argv_stops_and_persists_favorites() {
    let dir = std::env::temp_dir().join(format!("sysdeck-apps-bus-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let bin_dir = dir.join("bin");
    let desk_dir = dir.join("applications");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(&desk_dir).unwrap();

    let exe = bin_dir.join("alacritty");
    fs::write(&exe, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        desk_dir.join("Alacritty.desktop"),
        "[Desktop Entry]\nType=Application\nName=Alacritty\nExec=alacritty --working-directory /tmp\n",
    )
    .unwrap();

    let bus = PrivateBus::start();
    let units = Arc::new(Mutex::new(vec![(
        "pipewire.service".into(),
        "PipeWire".into(),
    )]));
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            PATH,
            FakeSystemdUser {
                units: units.clone(),
                calls: calls.clone(),
            },
        )
        .build()
        .await
        .unwrap();

    let store = Store::at(dir.join("config.toml"));
    let client = SessionApps::over(
        bus.connect().await,
        store,
        vec![desk_dir],
        vec![bin_dir.clone()],
    );

    let out = client
        .act(Action::LaunchTransient {
            name: "Alacritty".into(),
            program: "alacritty".into(),
            args: vec!["--working-directory".into(), "/tmp".into()],
            gpu: None,
        })
        .await
        .unwrap();
    let Outcome::Launched(unit_name) = out else {
        panic!("expected Launched");
    };
    assert!(unit_name.starts_with("app-sysdeck-alacritty-"));

    // Pinning and saving custom favorites persist to config.toml.
    client
        .act(Action::TogglePin {
            desktop_id: "Alacritty.desktop".into(),
            name: "Alacritty".into(),
        })
        .await
        .unwrap();
    client
        .act(Action::SaveFavorite {
            replacing: None,
            app: FavoriteApp {
                name: "Btop".into(),
                program: "btop".into(),
                args: vec![],
                terminal: true,
            },
        })
        .await
        .unwrap();

    let snap = client.read().await.unwrap();
    // `pipewire.service` is excluded; only `app-sysdeck-*.service` appears!
    assert_eq!(snap.running.len(), 1);
    assert_eq!(snap.running[0].unit, unit_name);
    assert!(snap.is_pinned("Alacritty.desktop"));
    assert_eq!(snap.custom_favorites[0].name, "Btop");

    // Non-app-sysdeck units cannot be stopped through this client!
    assert!(
        client
            .act(Action::StopUnit("pipewire.service".into()))
            .await
            .is_err()
    );
    client
        .act(Action::StopUnit(unit_name.clone()))
        .await
        .unwrap();

    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            format!(
                "start mode=fail slice=app.slice bin={} argc=3",
                exe.display()
            ),
            format!("stop {unit_name} replace"),
        ]
    );
}

mod gpu;
