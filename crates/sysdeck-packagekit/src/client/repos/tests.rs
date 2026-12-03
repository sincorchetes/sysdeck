//! The repositories of the real PackageKit daemon with its `dummy` backend.

use sysdeck_testutil::{PrivateBus, RealPackageKit, serve_polkit};

use super::*;
use crate::model::Exit;

#[tokio::test(flavor = "multi_thread")]
async fn the_repositories_are_listed_and_one_is_disabled_with_a_yes_from_polkit() {
    let bus = PrivateBus::start();
    let Some(_daemon) = RealPackageKit::start(&bus).await else {
        return;
    };
    let client = PackageKit::new(bus.connect().await);
    let daemon = client.daemon().await.unwrap();
    assert!(daemon.lists_repos() && daemon.enables_repos(), "{daemon:?}");
    let repos = client.repos().await.unwrap();
    let first = repos.first().expect("the dummy backend has repositories");

    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let options = Options {
        interactive: true,
        ..Options::default()
    };
    let done = client
        .enable_repo(&first.id, !first.enabled, options)
        .await
        .unwrap();
    assert_eq!(done.exit, Exit::Success, "{done:?}");
    assert!(!asked.lock().unwrap().is_empty(), "polkit was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_id_that_cannot_name_a_repository_is_never_sent() {
    let bus = PrivateBus::start();
    let client = PackageKit::new(bus.connect().await);
    for bad in ["", "a\nb"] {
        for result in [
            client.plan_repo_removal(bad).await.map(|_| ()),
            client
                .remove_repo(bad, Options::default())
                .await
                .map(|_| ()),
            client
                .enable_repo(bad, true, Options::default())
                .await
                .map(|_| ()),
        ] {
            assert!(matches!(result, Err(Error::Invalid(_))), "{bad:?}");
        }
    }
}
