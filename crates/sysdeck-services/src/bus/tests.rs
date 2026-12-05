use super::*;

/// On a machine with systemd the real services are read; elsewhere there is nothing to check.
#[tokio::test]
async fn the_real_systemd_is_read_when_there_is_one() {
    if !std::path::Path::new("/run/systemd/system").exists() {
        return;
    }
    let snapshot = Bus::default().read().await.expect("systemd answers");
    assert!(
        snapshot
            .services
            .iter()
            .any(|s| s.name.ends_with(".service") && !s.user)
    );
    assert!(snapshot.timers.iter().all(|t| t.name.ends_with(".timer")));
    assert!(snapshot.system.is_some_and(|t| !t.default.is_empty()));
}

#[tokio::test]
async fn the_real_boot_is_analyzed_when_there_is_one() {
    if !std::path::Path::new("/run/systemd/system").exists() {
        return;
    }
    let analysis = Bus::default()
        .analyze(false)
        .await
        .expect("systemd answers");
    if analysis.summary.is_some() {
        assert!(!analysis.blame.is_empty() && !analysis.chain.is_empty());
    }
}
