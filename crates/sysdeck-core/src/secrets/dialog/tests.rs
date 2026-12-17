use std::{
    fs,
    os::unix::fs::{MetadataExt, PermissionsExt},
    sync::atomic::{AtomicUsize, Ordering},
};

use super::*;

const SERVICE: &str = "org.freedesktop.NetworkManager.openconnect";

/// A folder of the test, removed when it ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-dialog-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, text: &str, mode: u32) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }

    /// A program that logs in: it prints what it was started with and what it was given.
    fn program(&self, body: &str) -> PathBuf {
        self.write("auth-dialog", &format!("#!/bin/sh\n{body}\n"), 0o755)
    }

    fn plugin(&self, service: &str, program: &Path) -> PathBuf {
        self.write(
            "nm-plugin.name",
            &format!(
                "[VPN Connection]\nname=x\nservice={service}\n\n[GNOME]\nauth-dialog={}\n",
                program.display()
            ),
            0o644,
        )
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Who owns what the test makes: whoever runs it.
fn me() -> u32 {
    let scratch = Scratch::new();
    fs::metadata(&scratch.0).unwrap().uid()
}

fn find_here(scratch: &Scratch, service: &str) -> Option<PathBuf> {
    find_owned_by(std::slice::from_ref(&scratch.0), service, me())
}

#[test]
fn the_program_is_the_one_the_plugin_names_for_its_service() {
    let scratch = Scratch::new();
    let program = scratch.program("true");
    scratch.plugin(SERVICE, &program);
    assert_eq!(find_here(&scratch, SERVICE), Some(program));
}

#[test]
fn only_the_plugins_that_log_in_with_a_window_have_one_found() {
    let scratch = Scratch::new();
    let program = scratch.program("true");
    scratch.plugin("org.freedesktop.NetworkManager.openvpn", &program);
    assert_eq!(
        find_here(&scratch, "org.freedesktop.NetworkManager.openvpn"),
        None
    );
    assert_eq!(find_here(&scratch, SERVICE), None, "another service's file");
}

#[test]
fn a_file_that_is_not_root_s_or_is_writable_by_others_is_not_believed() {
    let scratch = Scratch::new();
    let program = scratch.program("true");
    let file = scratch.plugin(SERVICE, &program);
    assert_eq!(
        find_owned_by(std::slice::from_ref(&scratch.0), SERVICE, me() + 1),
        None
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
    assert_eq!(find_here(&scratch, SERVICE), None);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o666)).unwrap();
    assert_eq!(find_here(&scratch, SERVICE), None);
}

#[test]
fn a_program_that_is_not_there_or_not_absolute_is_not_found() {
    let scratch = Scratch::new();
    scratch.plugin(SERVICE, Path::new("/nonexistent/auth-dialog"));
    assert_eq!(find_here(&scratch, SERVICE), None);
    scratch.plugin(SERVICE, Path::new("auth-dialog"));
    assert_eq!(find_here(&scratch, SERVICE), None);
}

#[test]
fn what_the_program_says_is_pairs_until_an_empty_line_and_only_well_formed_names() {
    let said =
        "cookie\nabc=def\ngateway\n1.2.3.4\nBad Name\nx\nresolve\nhost:1.2.3.4\n\n\nignored\nv\n";
    assert_eq!(
        parse_output(said),
        [
            ("cookie".to_owned(), "abc=def".to_owned()),
            ("gateway".to_owned(), "1.2.3.4".to_owned()),
            ("resolve".to_owned(), "host:1.2.3.4".to_owned()),
        ]
    );
    assert!(parse_output("").is_empty());
    assert!(parse_output("\n\ncookie\nx\n").is_empty());
}

#[test]
fn what_the_program_says_is_bounded() {
    let many: String = (0..MAX_PAIRS + 5).map(|n| format!("k{n}\nv\n")).collect();
    assert_eq!(parse_output(&many).len(), MAX_PAIRS);
    let long = format!("cookie\n{}\ngateway\nok\n", "x".repeat(MAX_VALUE + 1));
    assert_eq!(
        parse_output(&long),
        [("gateway".to_owned(), "ok".to_owned())]
    );
    let exact = format!("cookie\n{}\n", "x".repeat(MAX_VALUE));
    assert_eq!(parse_output(&exact).len(), 1);
}

fn request() -> Request {
    Request {
        uuid: "97e31376-ef8d".into(),
        id: "Work".into(),
        service: SERVICE.into(),
        data: HashMap::from([("gateway".to_owned(), "vpn.example".to_owned())]),
        secrets: HashMap::from([("cookie".to_owned(), "old".to_owned())]),
    }
}

#[test]
fn the_input_is_the_data_the_secrets_and_the_end() {
    let input = input_of(&request());
    assert_eq!(
        input,
        "DATA_KEY=gateway\nDATA_VAL=vpn.example\nSECRET_KEY=cookie\nSECRET_VAL=old\nDONE\n\n"
    );
    let mut sneaky = request();
    sneaky.data.insert("a\nDONE".into(), "b".into());
    sneaky.data.insert("c".into(), "d\ne".into());
    sneaky.data.insert("f".into(), "x".repeat(MAX_ITEM + 1));
    let input = input_of(&sneaky);
    assert_eq!(input.matches("DATA_KEY").count(), 1, "{input}");
}

#[test]
fn the_program_is_started_as_the_user_with_the_connection_and_what_it_says_is_taken() {
    let scratch = Scratch::new();
    let seen = scratch.0.join("seen");
    let program = scratch.program(&format!(
        "echo \"$@\" > {seen}\ncat > {seen}.in\nprintf 'cookie\\nabc\\ngateway\\ng\\n\\n\\n'",
        seen = seen.display()
    ));
    let said = run(&program, &request(), Duration::from_secs(10)).unwrap();
    assert_eq!(
        said,
        [
            ("cookie".to_owned(), "abc".to_owned()),
            ("gateway".to_owned(), "g".to_owned())
        ]
    );
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        format!("-u 97e31376-ef8d -n Work -s {SERVICE} -i\n")
    );
    assert_eq!(
        fs::read_to_string(scratch.0.join("seen.in")).unwrap(),
        input_of(&request())
    );
}

#[test]
fn a_program_that_fails_or_says_nothing_or_does_not_exist_says_why_the_user_did_not_log_in() {
    let scratch = Scratch::new();
    let wait = Duration::from_secs(10);
    let fails =
        scratch.program("printf 'cookie\\nabc\\n\\n\\n'; echo 'cannot open display' >&2; exit 1");
    let why = run(&fails, &request(), wait).unwrap_err();
    assert!(
        why.starts_with("the login program ended with exit status: 1"),
        "{why}"
    );
    assert!(why.ends_with(": cannot open display"), "{why}");
    let silent = scratch.write("silent", "#!/bin/sh\nexit 0\n", 0o755);
    assert_eq!(
        run(&silent, &request(), wait),
        Err("the login program said nothing".to_owned())
    );
    let missing = run(
        Path::new("/nonexistent/x"),
        &request(),
        Duration::from_secs(1),
    );
    assert!(
        missing
            .unwrap_err()
            .starts_with("the login program did not start")
    );
}

#[test]
fn what_the_program_complained_of_is_cleaned_and_only_its_end_is_kept() {
    assert_eq!(reason("it ended", b""), "it ended");
    assert_eq!(reason("it ended", b" a\x07b\nc \n"), "it ended: a b c");
    let long = format!("{}END", "x".repeat(1000));
    let said = reason("it ended", long.as_bytes());
    assert_eq!(said.len(), "it ended: ".len() + MAX_REASON);
    assert!(said.ends_with("xxEND"));
}

#[test]
fn a_program_that_takes_too_long_is_stopped() {
    let scratch = Scratch::new();
    let slow = scratch.program("sleep 30");
    let started = Instant::now();
    assert_eq!(
        run(&slow, &request(), Duration::from_millis(300)),
        Err("the login program took too long".to_owned())
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn asking_runs_it_off_the_thread_of_the_bus_and_gives_what_it_says() {
    let scratch = Scratch::new();
    let program = scratch.program("printf 'cookie\\nabc\\n\\n\\n'");
    let said = ask(program, request(), Duration::from_secs(10)).await;
    assert_eq!(said, Ok(vec![("cookie".to_owned(), "abc".to_owned())]));
}

#[test]
fn the_limits_are_what_they_say() {
    assert_eq!(MAX_NAME_FILE, 8192);
    assert_eq!(MAX_OUTPUT, 65536);
    assert_eq!(MAX_VALUE, 16384);
}

#[test]
fn a_plugin_file_that_is_too_long_is_not_read() {
    let scratch = Scratch::new();
    let program = scratch.program("true");
    let file = scratch.plugin(SERVICE, &program);
    let mut text = fs::read_to_string(&file).unwrap();
    let padding = MAX_NAME_FILE as usize - text.len() - 2;
    text.push_str(&format!("#{}\n", "x".repeat(padding)));
    assert_eq!(text.len() as u64, MAX_NAME_FILE);
    fs::write(&file, &text).unwrap();
    assert_eq!(find_here(&scratch, SERVICE), Some(program));
    text.push('x');
    fs::write(&file, &text).unwrap();
    assert_eq!(find_here(&scratch, SERVICE), None);
}

#[test]
fn a_file_of_the_user_is_not_the_file_of_root() {
    let scratch = Scratch::new();
    let program = scratch.program("true");
    scratch.plugin(SERVICE, &program);
    if me() != 0 {
        assert_eq!(find(std::slice::from_ref(&scratch.0), SERVICE), None);
    }
}

#[test]
fn the_limits_of_what_it_complains_of_are_what_they_say() {
    assert_eq!(MAX_ERRORS, 4096);
    assert_eq!(MAX_REASON, 300);
}
