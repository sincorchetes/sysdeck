//! `RunSourceNow`: the same method for a volume or a dataset, through the same checks as `RunNow`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use sysdeck_authz::AuthError;
use sysdeck_core::backups::ACTION_BACKUPS_RUN;

fn with_dataset() -> Machine {
    let mut machine = Machine::new();
    machine.volumes = Ok(vec!["vg0/data".into(), "zfs:tank/home".into()]);
    machine
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dataset_on_the_list_starts_a_run_through_the_same_polkit_action_and_is_noted() {
    let rig = rig(with_dataset(), Ok(())).await;
    assert_eq!(
        run_source(&rig, "zfs:tank/home", true).await.unwrap(),
        "started 00000000000000ab"
    );
    assert_eq!(asked(&rig), [(ACTION_BACKUPS_RUN.to_owned(), true)]);
    assert_eq!(encoded(&rig), ["cycle source=zfs:tank/home\n"]);
    let lines = rig.lines.0.lock().unwrap();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("backups run zfs:tank/home"), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_volume_asked_either_way_is_the_same_request_and_the_same_question() {
    let rig = rig(with_dataset(), Ok(())).await;
    run_now(&rig, "vg0/data", false).await.unwrap();
    run_source(&rig, "vg0/data", false).await.unwrap();
    assert_eq!(
        encoded(&rig),
        ["cycle vg=vg0 lv=data\n", "cycle vg=vg0 lv=data\n"]
    );
    assert_eq!(
        asked(&rig),
        [
            (ACTION_BACKUPS_RUN.to_owned(), false),
            (ACTION_BACKUPS_RUN.to_owned(), false)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_old_method_is_for_volumes_only_and_a_dataset_is_refused_before_polkit() {
    let rig = rig(with_dataset(), Ok(())).await;
    assert!(run_now(&rig, "zfs:tank/home", false).await.is_err());
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(encoded(&rig).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_a_source_is_refused_before_polkit_is_asked_and_noted() {
    let rig = rig(with_dataset(), Ok(())).await;
    let bad = [
        "",
        "vg0",
        "zfs:",
        "zfs:-x/y",
        "zfs:tank/../x",
        "zfs: tank/home",
        "ZFS:tank/home",
        "zfs:tank/home\n",
        "vg0/data;rm",
        "vg0/a/b",
    ];
    for text in bad {
        assert!(run_source(&rig, text, false).await.is_err(), "{text:?}");
    }
    assert!(rig.questions.lock().unwrap().is_empty());
    assert!(encoded(&rig).is_empty());
    assert_eq!(
        rig.lines.0.lock().unwrap().len(),
        bad.len(),
        "each is noted"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dataset_that_is_not_listed_is_refused_after_polkit_and_nobody_is_asked_to_run() {
    let rig = rig(with_dataset(), Ok(())).await;
    let error = run_source(&rig, "zfs:tank/other", false).await.unwrap_err();
    assert!(error.contains("not on the list"), "{error}");
    assert_eq!(asked(&rig).len(), 1, "polkit came first");
    assert!(encoded(&rig).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_polkit_never_reaches_the_list_for_a_dataset() {
    let rig = rig(with_dataset(), Err(AuthError::NotAuthorized)).await;
    assert!(run_source(&rig, "zfs:tank/home", true).await.is_err());
    assert_eq!(*rig.machine.list_reads.lock().unwrap(), 0);
    assert!(encoded(&rig).is_empty());
    assert!(rig.lines.0.lock().unwrap()[0].contains("refused"));
}
