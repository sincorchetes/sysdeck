use super::*;

#[test]
fn unit_slug_transient_name_validation_and_filtering_work() {
    assert_eq!(
        unit_slug("Mozilla Firefox (Nightly)!"),
        "mozilla-firefox-nightly"
    );
    assert_eq!(unit_slug("   ---   "), "app");

    assert!(valid_transient_unit_name("app-sysdeck-firefox-1.service"));
    assert!(!valid_transient_unit_name("sshd.service"));
    assert!(!valid_transient_unit_name("app-sysdeck-UPPER-1.service"));

    let app = DesktopApp {
        desktop_id: "org.mozilla.firefox.desktop".into(),
        name: "Firefox Web Browser".into(),
        summary: "Browse the Web".into(),
        program: "firefox".into(),
        args: vec!["--new-window".into()],
        terminal: false,
        categories: "Network, WebBrowser".into(),
    };
    assert!(app.matches_filter("FIRE"));
    assert!(app.matches_filter("browse"));
    assert!(!app.matches_filter("blender"));

    let snap = Snapshot {
        running: vec![],
        custom_favorites: vec![],
        pinned_ids: vec!["org.mozilla.firefox.desktop".into()],
        app_gpu: Default::default(),
        catalog: vec![app],
    };
    assert_eq!(snap.pinned_catalog_apps().len(), 1);
}
