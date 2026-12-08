use super::*;

#[test]
fn parses_xdg_exec_strips_field_codes_rejects_traversal_and_quotes_terminal_cmds() {
    let (prog, args) =
        parse_exec_line("/usr/bin/firefox --new-window %U --title \"My Tab 100%%\"").unwrap();
    assert_eq!(prog, "/usr/bin/firefox");
    assert_eq!(args, ["--new-window", "--title", "My Tab 100%"]);

    assert_eq!(
        format_terminal_command(&prog, &args).unwrap(),
        "/usr/bin/firefox --new-window --title 'My Tab 100%'"
    );
    assert_eq!(
        format_terminal_command("nvim", &["a'b.txt".into()]).unwrap(),
        "nvim 'a'\\''b.txt'"
    );

    assert_eq!(
        parse_exec_line("/usr/bin/../etc/shadow"),
        Err(AppError::Program)
    );
    assert_eq!(
        parse_exec_line("sh -c \"unclosed"),
        Err(AppError::UnclosedQuote)
    );
    assert_eq!(parse_exec_line("bad\nline"), Err(AppError::Program));

    assert!(valid_desktop_id("org.mozilla.firefox.desktop"));
    assert!(!valid_desktop_id("../firefox.desktop"));
    assert!(!valid_desktop_id("firefox"));

    let app = FavoriteApp {
        name: "Btop Monitor".into(),
        program: "btop".into(),
        args: vec!["--utf-force".into()],
        terminal: true,
    };
    assert_eq!(can_save(&[], None, &app), Ok(()));
    assert_eq!(
        can_save(std::slice::from_ref(&app), None, &app),
        Err(SaveAppError::Taken)
    );
    assert_eq!(
        can_save(std::slice::from_ref(&app), Some("Btop Monitor"), &app),
        Ok(())
    );
}
