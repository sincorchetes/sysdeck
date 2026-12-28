use std::{
    fs,
    os::unix::fs::PermissionsExt,
    sync::atomic::{AtomicUsize, Ordering},
};

use sysdeck_entry::catalog::Session;

use super::*;
use crate::Account;

/// A folder with a script in the place of the helper, removed when the test ends.
struct Helper(PathBuf);

impl Helper {
    fn new(script: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "sysdeck-launcher-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("helper");
        let source = dir.join("source");
        let script = format!("#!/bin/sh\ncd {}\n{script}\n", dir.display());
        fs::write(&source, script).unwrap();
        fs::set_permissions(&source, fs::Permissions::from_mode(0o755)).unwrap();
        // Copied by another process: a thread of this one that forks while the program is open
        // for writing would make running it fail ("Text file busy").
        let copied = Command::new("cp").args([&source, &path]).status().unwrap();
        assert!(copied.success());
        Self(dir)
    }

    fn run(&self, user: &str) -> io::Result<ExitStatus> {
        self.run_telling(user, Unwatched)
    }

    fn run_telling(&self, user: &str, watch: impl Watch + 'static) -> io::Result<ExitStatus> {
        let user = UserName::new(user).unwrap();
        let account = Account {
            uid: 1000,
            home: "/home/ana".into(),
            shell: "/bin/sh".into(),
        };
        let session = Session {
            id: "sway".into(),
            name: "Sway".into(),
            command: vec![],
            desktops: vec![],
        };
        let environment = Environment::new(&user, &account, &session, &[]);
        let command = ["sway".to_owned(), "--x".to_owned()];
        HelperLauncher::new(self.0.join("helper"))
            .telling(watch)
            .run(&user, &command, &environment)
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_helper_gets_the_user_and_the_command_and_reads_the_environment_from_its_input() {
    // The script gets no environment, so it names where `cat` is. Its shell sets `PWD` and a few
    // of its own: `HOME` and `USER` it does not.
    let helper = Helper::new(
        "PATH=/run/current-system/sw/bin:/usr/bin:/bin\n\
         printf '%s\\n' \"$@\" > args\ncat > input\n\
         printf '%s' \"${HOME-unset} ${USER-unset}\" > env\nexit 3",
    );

    let status = helper.run("ana").unwrap();

    assert_eq!(status.code(), Some(3));
    assert_eq!(helper.read("args"), "ana\nsway\n--x\n");
    assert!(helper.read("input").contains("HOME=/home/ana\0"));
    assert_eq!(helper.read("env"), "unset unset");
}

/// What the helper gets above is what the table of `sysdeck-session-exec` reads, flags of the
/// session command included: after the user they are the program's.
#[test]
fn the_arguments_the_helper_gets_are_the_ones_the_table_of_session_exec_reads() {
    let given: Vec<std::ffi::OsString> = ["ana", "sway", "--x", "-h"]
        .iter()
        .map(std::ffi::OsString::from)
        .collect();
    let invocation =
        sysdeck_session_exec::cli::read(&given, &mut Vec::new(), &mut Vec::new()).unwrap();
    assert!(!invocation.keep_input);
    assert_eq!(invocation.arguments, given);
}

/// Writes down, in the folder of `systemctl`, that the session ran.
struct Marks(PathBuf);

impl Launcher for Marks {
    fn run(&mut self, _: &UserName, _: &[String], _: &Environment) -> io::Result<ExitStatus> {
        let mut log = fs::read_to_string(self.0.join("log")).unwrap_or_default();
        log.push_str("session\n");
        fs::write(self.0.join("log"), log)?;
        Command::new("true").status()
    }
}

#[test]
fn the_greeter_is_stopped_before_the_session_runs_and_failing_to_does_not_keep_the_user_out() {
    let user = UserName::new("ana").unwrap();
    let account = Account {
        uid: 1000,
        home: "/".into(),
        shell: "/bin/sh".into(),
    };
    let session = Session {
        id: "sway".into(),
        name: "Sway".into(),
        command: vec![],
        desktops: vec![],
    };
    let environment = Environment::new(&user, &account, &session, &[]);
    for (ending, program) in [("exit 0", "helper"), ("exit 1", "helper"), ("", "missing")] {
        let systemctl = Helper::new(&format!("echo \"$@\" >> log\n{ending}"));
        let mut launcher = AfterGreeter::new(Marks(systemctl.0.clone()), systemctl.0.join(program));

        launcher.run(&user, &[], &environment).unwrap();

        let stop = if program == "helper" {
            "stop sysdeck-greeter.service\n"
        } else {
            ""
        };
        assert_eq!(
            systemctl.read("log"),
            format!("{stop}session\n"),
            "{ending}"
        );
    }
}

#[test]
fn a_helper_that_is_not_there_is_an_error() {
    let user = UserName::new("ana").unwrap();
    let helper = Helper::new("");
    let account = Account {
        uid: 1000,
        home: "/".into(),
        shell: "/bin/sh".into(),
    };
    let session = Session {
        id: "sway".into(),
        name: "Sway".into(),
        command: vec![],
        desktops: vec![],
    };
    let environment = Environment::new(&user, &account, &session, &[]);

    let mut launcher = HelperLauncher::new(helper.0.join("missing"));

    assert!(launcher.run(&user, &[], &environment).is_err());
}

/// What a launcher tells of the session it runs, in the order it tells it.
#[derive(Clone, Default)]
struct Seen(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Watch for Seen {
    fn running(&self, session: u32) {
        self.0.lock().unwrap().push(format!("running {session}"));
    }

    fn over(&self) {
        self.0.lock().unwrap().push("over".to_owned());
    }
}

#[test]
fn the_launcher_says_which_process_the_session_is_and_when_it_is_over() {
    let helper = Helper::new("cat > /dev/null\necho $$ > pid");
    let seen = Seen::default();

    helper.run_telling("ana", seen.clone()).unwrap();

    let session = helper.read("pid");
    let told = seen.0.lock().unwrap().clone();
    assert_eq!(
        told,
        [format!("running {}", session.trim()), "over".to_owned()]
    );
}

#[test]
fn a_session_that_ends_badly_is_over_all_the_same() {
    let helper = Helper::new("cat > /dev/null\nexit 3");
    let seen = Seen::default();

    let status = helper.run_telling("ana", seen.clone()).unwrap();

    assert_eq!(status.code(), Some(3));
    assert_eq!(
        seen.0.lock().unwrap().last().map(String::as_str),
        Some("over")
    );
}
