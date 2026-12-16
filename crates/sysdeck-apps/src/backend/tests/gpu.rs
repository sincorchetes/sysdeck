use super::*;

/// A `/sys` with the desktop of the user: NVIDIA, and an AMD card with `amdgpu`.
fn two_cards(dir: &std::path::Path) {
    for (pci, vendor, driver, boot) in [
        ("0000:01:00.0", "0x10de", "nvidia", true),
        ("0000:73:00.0", "0x1002", "amdgpu", false),
    ] {
        let device = dir.join("bus/pci/devices").join(pci);
        fs::create_dir_all(&device).unwrap();
        fs::write(device.join("class"), "0x030000\n").unwrap();
        fs::write(device.join("vendor"), format!("{vendor}\n")).unwrap();
        if boot {
            fs::write(device.join("boot_vga"), "1\n").unwrap();
        }
        std::os::unix::fs::symlink(
            format!("../../../bus/pci/drivers/{driver}"),
            device.join("driver"),
        )
        .unwrap();
    }
}

#[tokio::test]
async fn a_program_started_on_a_card_gets_the_environment_of_that_card_and_a_missing_card_is_refused()
 {
    let dir = std::env::temp_dir().join(format!("sysdeck-apps-gpu-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let bin_dir = dir.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let exe = bin_dir.join("glxgears");
    fs::write(&exe, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    two_cards(&dir.join("sys"));

    let bus = PrivateBus::start();
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            PATH,
            FakeSystemdUser {
                units: Arc::new(Mutex::new(vec![])),
                calls: calls.clone(),
            },
        )
        .build()
        .await
        .unwrap();
    let client = SessionApps::over(
        bus.connect().await,
        Store::at(dir.join("config.toml")),
        vec![],
        vec![bin_dir],
    )
    .with_sys_root(dir.join("sys"));
    let launch = |gpu: Option<&str>| {
        client.act(Action::LaunchTransient {
            name: "Gears".into(),
            program: "glxgears".into(),
            args: vec![],
            gpu: gpu.map(str::to_owned),
        })
    };

    launch(Some("0000:73:00.0")).await.unwrap();
    launch(None).await.unwrap();
    let refused = launch(Some("0000:09:00.0")).await;
    let bad_name = launch(Some("FOO=bar")).await;
    let _ = fs::remove_dir_all(&dir);

    assert!(matches!(refused, Err(Trouble::Other(m)) if m.contains("not available")));
    assert!(bad_name.is_err());
    let calls = calls.lock().unwrap();
    let starts = calls.iter().filter(|c| c.starts_with("start")).count();
    assert_eq!(starts, 2, "the refused ones never reach systemd");
    assert_eq!(
        calls
            .iter()
            .filter(|c| c.starts_with("env"))
            .collect::<Vec<_>>(),
        ["env DRI_PRIME=pci-0000_73_00_0 __GLX_VENDOR_LIBRARY_NAME=mesa"]
    );
}

#[tokio::test]
async fn the_card_chosen_for_an_application_is_kept_in_the_file_and_read_back() {
    let dir = std::env::temp_dir().join(format!("sysdeck-apps-keep-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let bus = PrivateBus::start();
    let client = SessionApps::over(
        bus.connect().await,
        Store::at(dir.join("config.toml")),
        vec![],
        vec![],
    );
    let set = |key: &str, gpu: Option<&str>| {
        client.act(Action::SetGpu {
            key: key.into(),
            gpu: gpu.map(str::to_owned),
        })
    };
    set("desktop:firefox.desktop", Some("0000:73:00.0"))
        .await
        .unwrap();
    set("junk", Some("0000:73:00.0")).await.unwrap();
    set("favorite:Blender", Some("FOO=bar")).await.unwrap();
    let kept = client.read().await.unwrap().app_gpu;
    assert_eq!(kept.get("desktop:firefox.desktop"), Some("0000:73:00.0"));
    assert_eq!(
        (kept.get("junk"), kept.get("favorite:Blender")),
        (None, None)
    );
    set("desktop:firefox.desktop", None).await.unwrap();
    assert!(client.read().await.unwrap().app_gpu.is_unset());
    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_program_for_wayland_is_told_which_egl_vendor_to_use_on_the_card_it_was_started_on() {
    let dir = std::env::temp_dir().join(format!("sysdeck-apps-egl-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let bin_dir = dir.join("bin");
    let egl = dir.join("egl_vendor.d");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(&egl).unwrap();
    for file in ["10_nvidia.json", "50_mesa.json"] {
        fs::write(egl.join(file), "{}").unwrap();
    }
    let exe = bin_dir.join("glmark2");
    fs::write(&exe, b"#!/bin/sh\n").unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    two_cards(&dir.join("sys"));

    let bus = PrivateBus::start();
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let _svc = bus
        .builder()
        .name(SERVICE)
        .serve_at(
            PATH,
            FakeSystemdUser {
                units: Arc::new(Mutex::new(vec![])),
                calls: calls.clone(),
            },
        )
        .build()
        .await
        .unwrap();
    let client = SessionApps::over(
        bus.connect().await,
        Store::at(dir.join("config.toml")),
        vec![],
        vec![bin_dir],
    )
    .with_sys_root(dir.join("sys"))
    .with_egl_dirs(vec![egl.clone()]);
    for pci in ["0000:73:00.0", "0000:01:00.0"] {
        let launch = Action::LaunchTransient {
            name: "Marks".into(),
            program: "glmark2".into(),
            args: vec![],
            gpu: Some(pci.into()),
        };
        client.act(launch).await.unwrap();
    }
    let calls = calls.lock().unwrap().clone();
    let _ = fs::remove_dir_all(&dir);

    let envs: Vec<&String> = calls.iter().filter(|c| c.starts_with("env")).collect();
    let (mesa, nvidia) = (
        format!("{}/50_mesa.json", egl.display()),
        format!("{}/10_nvidia.json", egl.display()),
    );
    assert_eq!(envs.len(), 2);
    assert!(
        envs[0].ends_with(&format!(
            "__GLX_VENDOR_LIBRARY_NAME=mesa __EGL_VENDOR_LIBRARY_FILENAMES={mesa}"
        )),
        "{}",
        envs[0]
    );
    assert!(
        envs[1].ends_with(&format!(
            "__VK_LAYER_NV_optimus=NVIDIA_only __EGL_VENDOR_LIBRARY_FILENAMES={nvidia}"
        )),
        "{}",
        envs[1]
    );
}
