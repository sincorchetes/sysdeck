use super::*;

/// A tree with `/sys` and `/proc` of a machine where scx_lavd is the scheduler, and its marker
/// of a declarative configuration.
fn scheduler_tree() -> std::path::PathBuf {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let root = std::env::temp_dir().join(format!(
        "sysdeck-power-sched-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let put = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    put("sys/kernel/sched_ext/state", "enabled\n");
    put("sys/kernel/sched_ext/root/ops", "lavd_1.1.4\n");
    put("proc/1491/comm", "scx_lavd\n");
    put("proc/1491/cmdline", "/bin/scx_lavd\0--autopower\0");
    put("NIXOS", "");
    root
}

#[tokio::test]
async fn the_scheduler_is_read_with_the_unit_that_runs_it_and_whether_the_machine_is_declarative() {
    let fake = Fake::with_systemd(Machine::default()).await;
    let root = scheduler_tree();
    let power = Power::reading(
        fake.client().await,
        root.join("sys"),
        root.join("proc"),
        root.join("NIXOS"),
    );
    let scheduler = power.snapshot().await.unwrap().scheduler.unwrap();
    assert_eq!(
        (scheduler.running, scheduler.name.as_str()),
        (true, "lavd_1.1.4")
    );
    assert_eq!(scheduler.args.as_deref(), Some("--autopower"));
    assert_eq!(scheduler.unit.as_deref(), Some("scx.service"));
    assert!(scheduler.declarative);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn without_systemd_knowing_the_process_the_scheduler_has_no_unit() {
    let fake = Fake::start(Machine::default()).await;
    let root = scheduler_tree();
    let power = Power::reading(
        fake.client().await,
        root.join("sys"),
        root.join("proc"),
        root.join("nothing"),
    );
    let scheduler = power.snapshot().await.unwrap().scheduler.unwrap();
    assert!(scheduler.unit.is_none() && !scheduler.declarative);
    let _ = std::fs::remove_dir_all(root);
}

#[tokio::test]
async fn the_unit_of_the_scheduler_is_restarted_or_stopped_through_systemd_from_a_key_press() {
    use sysdeck_core::dbus::UnitAction;
    let fake = Fake::with_systemd(Machine::default()).await;
    let power = Power::new(fake.client().await);
    for action in [UnitAction::Restart, UnitAction::Stop] {
        power
            .run(&Command::Scheduler {
                unit: "scx.service".into(),
                action,
            })
            .await
            .unwrap();
    }
    assert_eq!(
        *fake.calls.lock().unwrap(),
        ["RestartUnit scx.service", "StopUnit scx.service"]
    );
    let refused = power
        .run(&Command::Scheduler {
            unit: "not-a-unit".into(),
            action: UnitAction::Stop,
        })
        .await
        .unwrap_err();
    assert!(refused.contains("does not apply"), "{refused}");
}

#[test]
fn a_command_on_the_scheduler_is_followed_by_a_reading() {
    assert!(
        Command::Scheduler {
            unit: "scx.service".into(),
            action: sysdeck_core::dbus::UnitAction::Restart
        }
        .rereads()
    );
}
