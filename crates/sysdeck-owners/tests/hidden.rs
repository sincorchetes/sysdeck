//! A program of sysdeck that makes its memory private (`PR_SET_DUMPABLE 0`, as the ones that hold
//! a password do) has no readable `/proc/<pid>/exe` for others. It is told while it is still
//! dumpable, and stays an owner afterwards; one that hides before it was ever told is not one.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Arc,
};

use rustix::process::{DumpableBehavior, set_dumpable_behavior};
use sysdeck_owners::{Denied, OnTheBus, Owners, Probe, serve};
use sysdeck_testutil::PrivateBus;

const NAME: &str = "sysdeck";
const BUS: &str = "SYSDECK_OWNERS_TEST_BUS";
const HIDE_FIRST: &str = "SYSDECK_OWNERS_TEST_HIDE_FIRST";

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// The program that is an owner by its name, which connects to the bus and does what the lines
/// on its input say.
#[tokio::test]
#[ignore = "only run as the program that the other tests start"]
async fn a_program_that_hides() {
    let Ok(address) = std::env::var(BUS) else {
        return;
    };
    let connection = zbus::connection::Builder::address(address.as_str())
        .build()
        .await
        .unwrap();
    if std::env::var_os(HIDE_FIRST).is_some() {
        set_dumpable_behavior(DumpableBehavior::NotDumpable).unwrap();
    }
    println!("{}", connection.unique_name().unwrap());
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    set_dumpable_behavior(DumpableBehavior::NotDumpable).unwrap();
    println!("hidden");
    line.clear();
    std::io::stdin().read_line(&mut line).unwrap();
}

struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    name: String,
}

impl Client {
    fn start(program: &Path, address: &str, hide_first: bool) -> Self {
        let mut command = Command::new(program);
        command
            .args([
                "a_program_that_hides",
                "--exact",
                "--include-ignored",
                "--nocapture",
            ])
            .env(BUS, address)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if hide_first {
            command.env(HIDE_FIRST, "1");
        }
        let mut child = command.spawn().unwrap();
        let input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        // The harness says a few lines before the test does.
        let name = loop {
            let mut line = String::new();
            assert_ne!(output.read_line(&mut line).unwrap(), 0, "it ended");
            if line.starts_with(':') {
                break line.trim().to_owned();
            }
        };
        Self {
            child,
            input,
            output,
            name,
        }
    }

    fn hide(&mut self) {
        writeln!(self.input, "hide").unwrap();
        loop {
            let mut line = String::new();
            assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "it ended");
            if line.trim() == "hidden" {
                return;
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A folder and a file of ours called like an owner, which is a copy of this test program.
fn the_owner_file() -> (PathBuf, PathBuf) {
    let folder = std::env::temp_dir().join(format!("sysdeck-owners-hidden-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    let file = folder.join(NAME);
    fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    (folder, file)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_that_hides_after_it_was_told_stays_one_and_one_that_hides_first_is_not() {
    let (folder, file) = the_owner_file();
    let bus = PrivateBus::start();
    let (ours, theirs) = sysdeck_owners::channel::pair().unwrap();
    std::thread::spawn(move || serve::serve(&theirs, Path::new("/proc"), me(), &[NAME]));
    let owners = OnTheBus::new(bus.connect().await, Arc::new(Probe::over(ours, None)));

    let mut told = Client::start(&file, bus.address(), false);
    assert_eq!(owners.check(&told.name).await, Ok(()));
    told.hide();
    assert_eq!(owners.check(&told.name).await, Ok(()), "after it hid");

    let hidden = Client::start(&file, bus.address(), true);
    assert_eq!(owners.check(&hidden.name).await, Err(Denied::Unknown));
    // A program that can be read and is not an owner is refused all the same.
    let stranger = bus.connect().await;
    let name = stranger.unique_name().unwrap().to_string();
    assert!(matches!(
        owners.check(&name).await,
        Err(Denied::NotOwner(_))
    ));
    drop((told, hidden));
    let _ = fs::remove_dir_all(folder);
}
