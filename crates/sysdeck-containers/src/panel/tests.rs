use std::{path::PathBuf, sync::Arc};

use crossterm::event::KeyCode;
use ratatui::{Terminal, backend::TestBackend};
use sysdeck_panel::{Focus, PanelView};

use super::*;
use crate::{
    job::tests_support::Fake,
    model::{Container, ContainerState, EngineEndpoint, EngineInfo, EngineKind, Image, Snapshot},
};

const RUNNING_ID: &str = "0123456789abcdef0123456789abcdef";
const STOPPED_ID: &str = "abcdef0123456789abcdef0123456789";
const FREE_IMG: &str = "fedcba9876543210fedcba9876543210";

fn snapshot(rootless: bool) -> Snapshot {
    let podman = EngineEndpoint {
        kind: EngineKind::Podman,
        socket: PathBuf::from(if rootless {
            "/run/user/1000/podman/podman.sock"
        } else {
            "/run/podman/podman.sock"
        }),
        rootless_path: rootless,
    };
    let docker = EngineEndpoint {
        kind: EngineKind::Docker,
        socket: PathBuf::from("/run/docker.sock"),
        rootless_path: false,
    };
    Snapshot {
        engines: vec![podman.clone(), docker],
        active: 0,
        info: EngineInfo {
            endpoint: podman,
            version: "5.3.1".into(),
            daemon_rootless: rootless,
            selinux: true,
        },
        containers: vec![
            Container {
                id: RUNNING_ID.into(),
                name: "caddy".into(),
                image: "caddy:2".into(),
                command: "caddy run".into(),
                state: ContainerState::Running,
                status: "Up 4 hours".into(),
                ports: vec!["80->80/tcp".into()],
                mounts: vec!["/srv/www:/usr/share/caddy:ro".into()],
                unlabeled_binds: 1,
            },
            Container {
                id: STOPPED_ID.into(),
                name: "old-job".into(),
                image: "alpine:3.20".into(),
                command: "/bin/sh".into(),
                state: ContainerState::Exited,
                status: "Exited (0)".into(),
                ports: vec![],
                mounts: vec![],
                unlabeled_binds: 0,
            },
        ],
        images: vec![Image {
            id: FREE_IMG.into(),
            repo_tags: vec!["busybox:latest".into()],
            size: 4_200_000,
            containers: 0,
        }],
    }
}

fn panel(rootless: bool) -> ContainersPanel {
    let mut p = ContainersPanel::with(Arc::new(Fake::default()));
    p.apply(Box::new(Message::Snapshot(Ok(snapshot(rootless)))));
    p
}

fn press(p: &mut ContainersPanel, c: char) {
    p.handle_key(KeyCode::Char(c), Focus::Work);
}

fn key(p: &mut ContainersPanel, code: KeyCode) {
    p.handle_key(code, Focus::Work);
}

fn type_in(p: &mut ContainersPanel, text: &str) {
    text.chars().for_each(|c| press(p, c));
}

fn sent(p: &mut ContainersPanel) -> Vec<Request> {
    std::iter::from_fn(|| p.waiting.as_mut()?.try_recv().ok()).collect()
}

fn screen(p: &mut ContainersPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(115, 32)).unwrap();
    term.draw(|f| p.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

#[test]
fn lifecycle_rootful_badge_shell_handoff_and_engine_switching_work() {
    let mut rf = panel(false);
    assert!(screen(&mut rf).contains("[ROOTFUL (root-equivalent)]"));
    press(&mut rf, 'o');
    assert!(screen(&mut rf).contains("WARNING: rootful daemon"));
    press(&mut rf, 'y');
    assert_eq!(
        rf.take_command().as_deref(),
        Some("podman exec -it 0123456789ab /bin/sh")
    );
    assert_eq!(rf.take_command(), None);

    let mut p = panel(true);
    let scr = screen(&mut p);
    assert!(scr.contains("[rootless]") && scr.contains("[SELinux]") && scr.contains("[no :Z/:z]"));
    press(&mut p, 't');
    press(&mut p, 'y');
    press(&mut p, 'E');
    assert_eq!(
        sent(&mut p),
        [
            Request::Act(Action::Stop(RUNNING_ID.into())),
            Request::Act(Action::SwitchEngine(1)),
        ]
    );
}

#[test]
fn removing_running_container_is_blocked_and_stopped_requires_12_hex_id_with_toctou_guard() {
    let mut p = panel(true);
    press(&mut p, 'x');
    assert!(!p.captures_text() && sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("stop caddy first"));

    // Move to stopped container (`old-job`).
    press(&mut p, 'j');
    press(&mut p, 'x');
    assert!(p.captures_text());
    type_in(&mut p, "wrong");
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());

    // TOCTOU: container transitions to running while user types the 12-char ID.
    press(&mut p, 'x');
    type_in(&mut p, "abcdef012345");
    let mut drifted = snapshot(true);
    drifted.containers[1].state = ContainerState::Running;
    p.apply(Box::new(Message::Snapshot(Ok(drifted))));
    key(&mut p, KeyCode::Enter);
    assert!(sent(&mut p).is_empty());
    assert!(p.notice.as_ref().unwrap().0.contains("changed state"));

    // Restore stopped snapshot and confirm removal.
    p.apply(Box::new(Message::Snapshot(Ok(snapshot(true)))));
    press(&mut p, 'x');
    type_in(&mut p, "abcdef012345");
    key(&mut p, KeyCode::Enter);
    assert_eq!(
        sent(&mut p),
        [Request::Act(Action::RemoveContainer(TargetPin {
            id: STOPPED_ID.into(),
            short_id: "abcdef012345".into(),
            label: "old-job".into(),
        }))]
    );
}

#[test]
fn logs_modal_scrolls_and_closes_and_nixos_snippet_renders() {
    let mut p = panel(true);
    press(&mut p, 'l');
    assert_eq!(
        sent(&mut p),
        [Request::Logs {
            id: RUNNING_ID.into(),
            name: "caddy".into(),
        }]
    );
    p.apply(Box::new(Message::Logs {
        name: "caddy".into(),
        result: Ok(vec!["boot ok".into(), "listening :80".into()]),
    }));
    assert!(p.captures_text());
    assert!(screen(&mut p).contains("listening :80"));
    key(&mut p, KeyCode::Esc);
    assert!(!p.captures_text());

    assert_eq!(p.nixos(), None);
    p.declarative = true;
    assert!(
        p.nixos()
            .unwrap()
            .contains("virtualisation.podman.enable = true;")
    );
}
