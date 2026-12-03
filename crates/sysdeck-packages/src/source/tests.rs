//! The source against the real PackageKit daemon with its `dummy` backend.

use sysdeck_packagekit::Change;
use sysdeck_testutil::{PrivateBus, RealPackageKit};

use super::*;
use crate::act::Act;

#[tokio::test(flavor = "multi_thread")]
async fn the_list_a_search_and_what_a_package_is_about() {
    let bus = PrivateBus::start();
    let Some(_daemon) = RealPackageKit::start(&bus).await else {
        return;
    };
    let live = Live::on(bus.connect().await);
    assert_eq!(live.daemon().await.unwrap().backend, "dummy");
    let installed = live.list(Query::Installed).await.unwrap();
    assert!(!installed.is_empty());
    let found = live.list(Query::Search("power".into())).await.unwrap();
    let id = found
        .first()
        .expect("the dummy backend finds it")
        .id
        .clone();
    let about = live.about(id.clone()).await.unwrap();
    assert!(!about.details.summary.is_empty());
    assert!(about.versions.iter().all(|p| p.id.name() == id.name()));
    live.plan(Act::Packages(Change::Remove(vec![installed[0].id.clone()])))
        .await
        .unwrap();
}
