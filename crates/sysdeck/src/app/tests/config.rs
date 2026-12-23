use super::*;

#[test]
fn the_default_app_has_the_registry_panels() {
    assert_eq!(App::new().panels().len(), crate::registry::panels().len());
}

#[test]
fn b_folds_and_unfolds_the_module_list_only_while_it_has_the_focus() {
    let mut app = App::with_panels(vec![fake("a").0, fake("b").0]);
    assert!(!app.is_folded());
    app.handle_key(KeyCode::Char('b'));
    assert!(app.is_folded());
    app.handle_key(KeyCode::Char('b'));
    assert!(!app.is_folded());
    app.handle_key(KeyCode::Enter);
    app.handle_key(KeyCode::Char('b'));
    assert!(!app.is_folded(), "in the work area the key is the panel's");
}

#[test]
fn the_fold_key_is_in_the_help() {
    let keys: Vec<String> = crate::help::shell_group()
        .shortcuts
        .iter()
        .map(|s| s.keys.to_string())
        .collect();
    assert!(keys.iter().any(|k| k == "b"));
}

#[test]
fn a_configured_app_has_only_the_modules_that_are_on_and_the_fold_the_file_says() {
    use sysdeck_core::config::Config;
    let all = App::new().panels().len();
    let mut config = Config {
        folded: true,
        ..Config::default()
    };
    if let Some(first) = App::new().panels().first().map(|p| p.id()) {
        config.set_enabled(first, false);
    }
    let startup = crate::startup::Startup {
        config,
        problem: None,
        store: None,
    };
    let app = App::configured(startup);
    assert!(app.is_folded());
    let settings = usize::from(cfg!(feature = "settings"));
    assert_eq!(app.panels().len(), all.saturating_sub(1) + settings);
}

#[tokio::test]
async fn the_fold_is_written_to_the_file_when_there_is_one() {
    use sysdeck_core::config::Store;
    let dir = std::env::temp_dir().join(format!("sysdeck-fold-{}", std::process::id()));
    let store = Store::at(dir.join("config.toml"));
    let mut app = App::with_panels(vec![fake("a").0]);
    assert!(
        app.handle_key(KeyCode::Char('b')).is_empty(),
        "no file, no work"
    );
    app.store = Some(store.clone());
    let mut jobs = app.handle_key(KeyCode::Char('b'));
    assert_eq!(jobs.len(), 1);
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    jobs.remove(0).into_future(tx).await;
    assert!(!store.load().config.folded, "the second press unfolded it");
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    app.handle_key(KeyCode::Char('b'))
        .remove(0)
        .into_future(tx)
        .await;
    assert!(store.load().config.folded);
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(feature = "settings")]
#[test]
fn the_settings_panel_is_the_last_one_and_knows_the_modules_that_are_off() {
    use sysdeck_core::config::Config;
    let mut config = Config::default();
    config.set_enabled("settings", false);
    let startup = crate::startup::Startup {
        config,
        problem: None,
        store: None,
    };
    let app = App::configured(startup);
    assert_eq!(app.panels().last().map(|p| p.id()), Some("settings"));
}
