use std::path::PathBuf;

use super::*;

#[test]
fn states_short_ids_rootless_detection_and_image_usage_work() {
    let ep = EngineEndpoint {
        kind: EngineKind::Podman,
        socket: PathBuf::from("/run/user/1000/podman/podman.sock"),
        rootless_path: true,
    };
    assert_eq!(ep.label(), "Podman (rootless)");
    assert_eq!(ep.kind.cli(), "podman");

    let info = EngineInfo {
        endpoint: ep.clone(),
        version: "5.3.1".into(),
        daemon_rootless: true,
        selinux: true,
    };
    assert!(info.is_rootless() && info.selinux);

    let c = Container {
        id: "0123456789abcdef0123456789abcdef".into(),
        name: "postgres".into(),
        image: "docker.io/library/postgres:17".into(),
        command: "postgres".into(),
        state: ContainerState::from_raw("Running"),
        status: "Up 2 hours".into(),
        ports: vec!["127.0.0.1:5432->5432/tcp".into()],
        mounts: vec![],
        unlabeled_binds: 0,
    };
    assert!(c.is_running() && !c.is_stopped());
    assert_eq!(c.short_id(), "0123456789ab");

    let img_used = Image {
        id: "abcdef0123456789abcdef0123456789".into(),
        repo_tags: vec!["docker.io/library/postgres:17".into()],
        size: 400_000_000,
        containers: 0,
    };
    let img_free = Image {
        id: "fedcba9876543210fedcba9876543210".into(),
        repo_tags: vec![],
        size: 7_000_000,
        containers: 0,
    };
    let snap = Snapshot {
        engines: vec![ep],
        active: 0,
        info,
        containers: vec![c],
        images: vec![img_used.clone(), img_free.clone()],
    };
    assert!(snap.image_used_by_any(&img_used));
    assert!(!snap.image_used_by_any(&img_free));
    assert_eq!(img_free.primary_tag(), "<none>:<none>");
    assert_eq!(clean("hi\x1b[2J\n"), "hi?[2J?");
}
