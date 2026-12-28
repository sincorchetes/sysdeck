use super::*;
use crate::favorite_app::{FavoriteApp, SaveAppError};

fn app(name: &str, program: &str) -> FavoriteApp {
    FavoriteApp {
        name: name.into(),
        program: program.into(),
        args: Vec::new(),
        terminal: false,
    }
}

#[test]
fn a_favorite_app_is_added_and_one_that_is_named_is_replaced_in_its_place() {
    let mut config = Config::default();
    config
        .save_favorite_app(None, app("Editor", "vim"))
        .unwrap();
    config.save_favorite_app(None, app("Mail", "mutt")).unwrap();
    assert_eq!(
        config.save_favorite_app(None, app("Mail", "aerc")),
        Err(SaveAppError::Taken)
    );
    config
        .save_favorite_app(Some("Editor"), app("Text", "helix"))
        .unwrap();
    let apps: Vec<_> = config
        .favorite_apps
        .iter()
        .map(|a| (a.name.as_str(), a.program.as_str()))
        .collect();
    assert_eq!(apps, [("Text", "helix"), ("Mail", "mutt")]);
}
