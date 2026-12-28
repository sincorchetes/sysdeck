//! The source against the real PackageKit daemon with its `dummy` backend.

use sysdeck_packagekit::Change;
use sysdeck_testutil::{PrivateBus, RealPackageKit};

use sysdeck_packagekit::Options;
use sysdeck_testutil::TempDir;

use super::*;
use crate::{
    act::{Act, PackageFile},
    file::{Pin, Trust},
};

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_changed_after_it_was_chosen_reaches_packagekit_neither_to_plan_nor_to_install()
{
    let bus = PrivateBus::start();
    let Some(_daemon) = RealPackageKit::start(&bus).await else {
        return;
    };
    let live = Live::on(bus.connect().await);
    let dir = TempDir::new("source");
    let file = dir.path().join("a.rpm");
    std::fs::write(&file, "package").unwrap();
    let path = file.to_str().unwrap().to_owned();
    let pin = Pin::take(&file, &Trust::through(&std::env::temp_dir())).unwrap();
    let details = sysdeck_packagekit::Details::default();
    let act = Act::File(PackageFile::new(path, None, &details, pin));
    assert!(
        live.plan(act.clone()).await.is_ok(),
        "as it was, it is read"
    );
    std::fs::write(&file, "pack4ge").unwrap();
    let changed = t!("file_changed").into_owned();
    let planned = live.plan(act.clone()).await.unwrap_err();
    assert_eq!(planned.to_string(), changed);
    let options = Options {
        interactive: false,
        ..Options::default()
    };
    let applied = live.apply(act, options).await.unwrap_err();
    assert_eq!(applied.to_string(), changed);
}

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

#[test]
fn a_service_that_was_not_given_its_files_is_said_with_the_command_in_both_languages() {
    let refused = zbus::Error::from(grant::REPOSITORIES.refused());
    assert_eq!(
        not_done(&refused),
        "sysdeck-repod has not been given the repository files. As root, run: sysdeck-grant \
         enable repod"
    );
    let spanish = t!("not_granted", locale = "es-ES", command = "sysdeck-grant x");
    assert_eq!(
        spanish,
        "A sysdeck-repod no se le han dado los archivos de repositorios. Como root, ejecuta: \
         sysdeck-grant x"
    );
}

#[test]
fn any_other_answer_of_the_repository_service_keeps_its_words() {
    let of_another = zbus::Error::from(grant::GROUPS.refused());
    assert!(!not_done(&of_another).contains("sysdeck-repod has not been given"));
    let gone = zbus::Error::FDO(Box::new(zbus::fdo::Error::ServiceUnknown("x".into())));
    assert_eq!(not_done(&gone), t!("no_service"));
    let denied = zbus::Error::FDO(Box::new(zbus::fdo::Error::AccessDenied(
        "not\tallowed".into(),
    )));
    let said = not_done(&denied);
    assert!(said.contains("allowed") && !said.contains('\t'), "{said}");
}
