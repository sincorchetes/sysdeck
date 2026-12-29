use super::*;

fn run(args: &[&str]) -> (Result<Mode, u8>, String, String) {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let read = read(&args, &mut out, &mut err);
    (
        read,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn the_greeter_is_what_it_opens_as() {
    assert_eq!(run(&["--greeter"]).0, Ok(Mode::Greeter));
}

#[test]
fn with_no_option_it_says_what_to_give_and_ends_with_the_code_of_a_bad_use() {
    let (read, out, err) = run(&[]);
    assert_eq!(read, Err(USAGE));
    assert!(out.is_empty());
    assert!(err.contains("--greeter") && err.contains("--help"), "{err}");
}

#[test]
fn what_is_not_in_the_table_is_refused() {
    for args in [&["--power"][..], &["--greeter", "--greeter"], &["greeter"]] {
        let (read, _, err) = run(args);
        assert_eq!(read, Err(USAGE), "{args:?}");
        assert!(err.contains("sysdeck-softwindow"), "{err}");
    }
}

#[test]
fn the_help_lists_the_option_and_ends_well_and_the_version_is_one_line() {
    let (read, out, _) = run(&["--help"]);
    assert_eq!(read, Err(0));
    assert!(out.contains("--greeter"), "{out}");
    let (read, out, _) = run(&["--version"]);
    assert_eq!(read, Err(0));
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.starts_with("sysdeck-softwindow"), "{out}");
}
