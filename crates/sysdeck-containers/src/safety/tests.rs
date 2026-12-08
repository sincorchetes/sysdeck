use std::path::PathBuf;

use super::*;
use crate::model::{EngineEndpoint, EngineInfo};

fn sample_container(id: &str, state: ContainerState) -> Container {
    Container {
        id: id.into(),
        name: "web".into(),
        image: "nginx:alpine".into(),
        command: "nginx".into(),
        state,
        status: "Up".into(),
        ports: vec![],
        mounts: vec![],
        unlabeled_binds: 0,
    }
}

#[test]
fn hex_ids_running_removal_in_use_images_and_shell_commands_are_enforced() {
    assert!(valid_hex_id("0123456789ab"));
    assert!(valid_hex_id(
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
    ));
    assert!(!valid_hex_id("0123456789a"));
    assert!(!valid_hex_id("../containers/json"));
    assert!(!valid_hex_id("0123456789ab;rm -rf /"));

    let running = sample_container("0123456789abcdef01234567", ContainerState::Running);
    assert_eq!(check_start(&running), Err(Denial::AlreadyRunning));
    assert_eq!(
        check_remove_container(&running),
        Err(Denial::RunningMustStopFirst)
    );
    assert_eq!(
        exec_shell_command(EngineKind::Podman, &running).unwrap(),
        "podman exec -it 0123456789ab /bin/sh"
    );

    let stopped = sample_container("0123456789abcdef01234567", ContainerState::Exited);
    assert_eq!(check_stop(&stopped), Err(Denial::NotRunning));
    assert_eq!(
        exec_shell_command(EngineKind::Docker, &stopped),
        Err(Denial::NotRunning)
    );
    assert_eq!(
        check_remove_container(&stopped).unwrap().short_id,
        "0123456789ab"
    );

    let ep = EngineEndpoint {
        kind: EngineKind::Podman,
        socket: PathBuf::from("/run/user/1000/podman/podman.sock"),
        rootless_path: true,
    };
    let img = Image {
        id: "abcdef0123456789abcdef01".into(),
        repo_tags: vec!["nginx:alpine".into()],
        size: 1024,
        containers: 1,
    };
    let snap = Snapshot {
        engines: vec![ep.clone()],
        active: 0,
        info: EngineInfo {
            endpoint: ep,
            version: "5.3".into(),
            daemon_rootless: true,
            selinux: false,
        },
        containers: vec![stopped],
        images: vec![img.clone()],
    };
    assert_eq!(check_remove_image(&snap, &img), Err(Denial::ImageInUse));
}
