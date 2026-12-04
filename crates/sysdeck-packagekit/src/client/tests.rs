//! The client against the real PackageKit daemon with its `dummy` backend (see
//! `sysdeck_testutil::RealPackageKit`): the answers are made up, but they come as the real
//! protocol speaks them. Where user namespaces are not allowed the daemon is not tried.

use sysdeck_testutil::{PrivateBus, RealPackageKit, serve_polkit};
use tokio::sync::mpsc;

use super::*;
use crate::{Event, Exit, Info, Restart, Status};

const POWERTOP: &str = "powertop;1.8-1.fc8;i386;fedora";
const KERNEL: &str = "kernel;2.6.23-0.115.rc3.git1.fc8;i386;installed";
const GTKHTML: &str = "gtkhtml2;2.19.1-4.fc8;i386;fedora";

fn id(text: &str) -> PackageId {
    PackageId::parse(text).unwrap()
}

/// The daemon on a bus of its own, and a client of it. `None` where it cannot be started.
async fn started() -> Option<(PrivateBus, RealPackageKit, PackageKit)> {
    let bus = PrivateBus::start();
    let daemon = RealPackageKit::start(&bus).await?;
    let client = PackageKit::new(bus.connect().await);
    Some((bus, daemon, client))
}

fn all_updates() -> Change {
    Change::Update(vec![id(POWERTOP), id(KERNEL), id(GTKHTML)])
}

#[tokio::test(flavor = "multi_thread")]
async fn the_daemon_says_what_it_is() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let daemon = client.daemon().await.unwrap();
    assert_eq!(daemon.backend, "dummy");
    assert_eq!(daemon.version, "1.4.0");
    assert!(!daemon.locked);
    assert!(daemon.distro.starts_with("nixos"), "{daemon:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_daemon_it_is_unavailable() {
    let bus = PrivateBus::start();
    let client = PackageKit::new(bus.connect().await);
    assert_eq!(client.daemon().await, Err(Error::Unavailable));
    assert_eq!(client.updates().await, Err(Error::Unavailable));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_updates_come_with_how_much_each_matters() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let updates = client.updates().await.unwrap();
    let seen: Vec<(Info, &str)> = updates.iter().map(|p| (p.info, p.id.name())).collect();
    assert_eq!(
        seen,
        [
            (Info::Normal, "powertop"),
            (Info::Bugfix, "kernel"),
            (Info::Security, "gtkhtml2")
        ]
    );
    let urgency: Vec<u8> = updates.iter().map(|p| p.info.urgency()).collect();
    assert_eq!(urgency, [3, 4, 6]);
    assert_eq!(updates[0].id.version(), "1.8-1.fc8");
    assert_eq!(updates[0].id.arch(), "i386");
    assert_eq!(updates[0].id.source(), "fedora");
    assert_eq!(updates[0].summary, "Power consumption monitor");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_update_is_about_has_its_restart_its_cves_and_its_bugs() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let ids = [id(POWERTOP), id(KERNEL), id(GTKHTML)];
    let details = client.update_details(&ids).await.unwrap();
    assert_eq!(details.len(), 3);
    let kernel = details
        .iter()
        .find(|d| d.id.as_ref() == Some(&ids[1]))
        .unwrap();
    assert_eq!(kernel.restart, Restart::System);
    assert_eq!(kernel.cves.len(), 1);
    assert!(kernel.cves[0].contains("CVE-2007-3381"), "{kernel:?}");
    assert_eq!(kernel.bugs.len(), 2);
    assert!(
        kernel
            .text
            .starts_with("Update to newest upstream version.")
    );
    assert_eq!(kernel.issued, "2008-06-28T09:19:00");
    let worst = details.iter().map(|d| d.restart).max().unwrap();
    assert_eq!(worst, Restart::System);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_installed_packages_a_search_and_the_detail_of_one() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let installed = client.installed().await.unwrap();
    assert!(!installed.is_empty());
    assert!(installed.iter().all(|p| p.info == Info::Installed));

    let found = client.search("power", Search::Names).await.unwrap();
    assert!(!found.is_empty());
    let by_details = client.search("power", Search::Details).await.unwrap();
    assert!(!by_details.is_empty());

    let detail = client.details(&id(POWERTOP)).await.unwrap();
    assert_eq!(detail.summary, "Power consumption monitor");
    assert_eq!(detail.license, "GPL2");
    assert_eq!(detail.url, "http://live.gnome.org/powertop");
    assert_eq!(detail.size, 103_424);
    assert!(detail.description.starts_with("PowerTOP is a tool"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_cannot_be_sent_is_refused_before_it_is_sent() {
    let bus = PrivateBus::start();
    let client = PackageKit::new(bus.connect().await);
    // None of these reaches the bus, which has no PackageKit: they are not `Unavailable`.
    for text in ["", "   ", "a\nb", "a\u{1b}[2Jb"] {
        assert!(
            matches!(
                client.search(text, Search::Names).await,
                Err(Error::Invalid(_))
            ),
            "{text:?}"
        );
    }
    let long = "x".repeat(MAX_SEARCH + 1);
    assert!(matches!(
        client.search(&long, Search::Details).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        client.plan(&Change::Install(vec![])).await,
        Err(Error::Invalid(_))
    ));
    let many = vec![id(POWERTOP); MOST_IDS + 1];
    assert!(matches!(
        client.update_details(&many).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        client.plan(&Change::Remove(many)).await,
        Err(Error::Invalid(_))
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plan_says_what_would_change_and_asks_nobody() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    // There is no polkit on this bus: a simulation does not need it.
    let plan = client.plan(&all_updates()).await.unwrap();
    let kernel_updating = plan
        .iter()
        .any(|p| p.info == Info::Updating && p.id.name() == "kernel");
    assert!(kernel_updating, "{plan:?}");
    assert!(plan.iter().any(|p| p.info == Info::Downloading));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_polkit_does_not_allow_ends_failed_with_the_words_of_packagekit() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    // No polkit at all on this bus.
    let done = client
        .apply(&all_updates(), Options::default())
        .await
        .unwrap();
    assert_eq!(done.exit, Exit::Failed);
    let (_, words) = done.error.expect("PackageKit says why");
    assert!(words.contains("authentication"), "{words}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_asks_polkit_as_interactive_and_reports_how_it_went() {
    let Some((bus, _daemon, client)) = started().await else {
        return;
    };
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let (sender, mut events) = mpsc::unbounded_channel();
    let options = Options {
        interactive: true,
        events: Some(sender),
        cancel: None,
    };
    let done = client.apply(&all_updates(), options).await.unwrap();
    assert_eq!(done.exit, Exit::Success, "{done:?}");
    assert!(done.error.is_none());

    let asked = asked.lock().unwrap().clone();
    assert!(
        asked
            .iter()
            .any(|a| a.action.starts_with("org.freedesktop.packagekit.")),
        "{asked:?}"
    );
    let (mut seen, mut named) = (vec![], vec![]);
    while let Ok(event) = events.try_recv() {
        match event {
            Event::Progress(progress) => seen.push(progress),
            Event::Package(package) => named.push(package.id.name().to_owned()),
        }
    }
    assert!(
        named.iter().any(|n| n == "kernel"),
        "each package was told: {named:?}"
    );
    assert!(
        seen.iter().any(|p| p.status != Status::Waiting),
        "progress was told: {seen:?}"
    );
    assert!(seen.iter().all(|p| p.percent.is_none_or(|n| n <= 100)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_cache_is_refreshed_with_a_yes_from_polkit() {
    let Some((bus, _daemon, client)) = started().await else {
        return;
    };
    let (_polkit, asked) = serve_polkit(&bus, (true, false)).await;
    let done = client
        .refresh(Options {
            interactive: true,
            ..Options::default()
        })
        .await
        .unwrap();
    assert_eq!(done.exit, Exit::Success, "{done:?}");
    assert!(!asked.lock().unwrap().is_empty(), "polkit was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_versions_of_a_package_are_only_of_that_name() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let versions = client.versions(&id(POWERTOP)).await.unwrap();
    assert!(
        versions.iter().all(|p| p.id.name() == "powertop"),
        "{versions:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn another_version_can_be_planned_allowing_to_go_back() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    // The daemon accepts the flags and answers the simulation.
    client
        .plan(&Change::Replace(vec![id(POWERTOP)]))
        .await
        .unwrap();
}

#[test]
fn a_change_names_its_packages() {
    let ids = vec![id(POWERTOP)];
    for change in [
        Change::Install(ids.clone()),
        Change::Remove(ids.clone()),
        Change::Update(ids.clone()),
    ] {
        assert_eq!(change.ids(), ids.as_slice());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nothing_downloaded_nothing_waits_for_the_next_start() {
    let Some((_bus, _daemon, client)) = started().await else {
        return;
    };
    let offline = client.offline().await.unwrap();
    assert_eq!(offline, Offline::default());
}
