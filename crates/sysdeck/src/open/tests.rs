#![allow(clippy::unwrap_used)]

use super::*;

fn app(id: &str, terminal: bool) -> DesktopApp {
    DesktopApp {
        desktop_id: id.to_owned(),
        name: id.to_owned(),
        summary: String::new(),
        program: "program".to_owned(),
        args: vec![],
        terminal,
        categories: String::new(),
    }
}

#[test]
fn each_word_of_a_key_is_one_opener_and_nothing_else_is() {
    assert_eq!(Opener::parse("mail"), Some(Opener::Mail));
    assert_eq!(Opener::parse("web"), Some(Opener::Web));
    for other in ["", "Mail", "mail ", "mailto", "https", "../web"] {
        assert_eq!(Opener::parse(other), None, "{other:?}");
    }
}

#[test]
fn mail_asks_for_the_address_of_the_mail_and_the_web_for_that_of_a_page() {
    assert_eq!(Opener::Mail.mime_type(), "x-scheme-handler/mailto");
    assert_eq!(Opener::Web.mime_type(), "x-scheme-handler/https");
}

#[test]
fn the_application_chosen_is_the_one_that_starts() {
    let catalog = [app("a.desktop", false), app("b.desktop", false)];
    assert_eq!(
        choose(&catalog, Some("b.desktop")).map(|app| app.desktop_id.as_str()),
        Ok("b.desktop")
    );
}

#[test]
fn with_no_choice_or_an_unknown_one_nothing_starts() {
    let catalog = [app("a.desktop", false)];
    assert!(choose(&catalog, None).is_err());
    assert!(choose(&catalog, Some("gone.desktop")).is_err());
    assert!(choose(&[], Some("a.desktop")).is_err());
}

/// A home with one application that opens the mail, and the choice of the user for it.
fn home(chosen: bool) -> (sysdeck_testutil::TempDir, Dirs) {
    let temp = sysdeck_testutil::TempDir::new("open");
    let (config, data) = (temp.path().join("config"), temp.path().join("data"));
    let apps = data.join("applications");
    std::fs::create_dir_all(&apps).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        apps.join("a.desktop"),
        "[Desktop Entry]\nType=Application\nName=A\nExec=a\nMimeType=x-scheme-handler/mailto;\n",
    )
    .unwrap();
    if chosen {
        let list = "[Default Applications]\nx-scheme-handler/mailto=a.desktop\n";
        std::fs::write(config.join("mimeapps.list"), list).unwrap();
    }
    let dirs = Dirs {
        config_home: config,
        config_dirs: vec![],
        data_home: data,
        data_dirs: vec![],
    };
    (temp, dirs)
}

#[test]
fn the_program_is_the_one_the_files_choose_for_that_type() {
    let (_temp, dirs) = home(true);
    assert_eq!(
        default_in(&dirs, Opener::Mail),
        Ok(Some("a.desktop".to_owned()))
    );
    // Nothing opens an address of a page here.
    assert_eq!(default_in(&dirs, Opener::Web), Ok(None));
}

#[test]
fn with_no_choice_the_first_application_that_says_it_opens_the_type_is_the_one() {
    let (_temp, dirs) = home(false);
    assert_eq!(
        default_in(&dirs, Opener::Mail),
        Ok(Some("a.desktop".to_owned()))
    );
}

#[test]
fn an_application_that_needs_a_terminal_is_not_started_blind() {
    let catalog = [app("mutt.desktop", true)];
    assert!(choose(&catalog, Some("mutt.desktop")).is_err());
}
