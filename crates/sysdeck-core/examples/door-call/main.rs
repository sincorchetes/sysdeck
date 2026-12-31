//! An owner of the services of sysdeck for the virtual machine tests, installed there under the
//! name of an owner (`/opt/owner/sysdeck`): it comes in at the door of the service that `DEST`
//! names and makes one call, with the arguments and the output of `busctl call`, for the methods
//! the tests use. The tests used a copy of `busctl` while the owners called the services on the
//! bus; the door is no bus (`docs/design/keyring.md`, "The door"). Not installed by any package.
//!
//!   door-call [--user] [--timeout=N] call DEST PATH IFACE METHOD [SIGNATURE ARGS...]
//!
//! A descriptor argument (`h N`) is the file the program was given as `N`, opened again through
//! `/proc/self/fd`, which is how a pipe of the shell is read without holding its number.

use std::{fs::File, process::ExitCode};

use sysdeck_core::{backup_watch, clipboard, keyring, printing_service};
use zbus::Connection;

mod history;
mod printing;
mod vault;
mod watch;

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => return failed(&error.to_string()),
    };
    match runtime.block_on(run(&words)) {
        Ok(said) => {
            if !said.is_empty() {
                println!("{said}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => failed(&error.to_string()),
    }
}

fn failed(why: &str) -> ExitCode {
    eprintln!("Call failed: {why}");
    ExitCode::FAILURE
}

/// The destination, the method and what follows it, past the options, the path and the
/// interface.
fn call_of(words: &[String]) -> Option<(&str, &str, &[String])> {
    let at = words.iter().position(|word| word == "call")?;
    let destination = words.get(at + 1)?;
    let (method, rest) = words.get(at + 4..)?.split_first()?;
    Some((destination.as_str(), method.as_str(), rest))
}

/// The file `N` of `h N`.
fn descriptor(word: Option<&String>) -> Result<zbus::OwnedFd, Failure> {
    let number: u32 = word.ok_or("a descriptor is missing")?.parse()?;
    let file = File::open(format!("/proc/self/fd/{number}"))?;
    Ok(std::os::fd::OwnedFd::from(file).into())
}

fn text(args: &[String], at: usize) -> Result<&str, Failure> {
    Ok(args.get(at).ok_or("an argument is missing")?.as_str())
}

/// `busctl`'s way of writing a string.
fn quoted(text: &str) -> String {
    format!("{text:?}")
}

fn unit((): ()) -> String {
    String::new()
}

async fn run(words: &[String]) -> Result<String, Failure> {
    let (destination, method, args) =
        call_of(words).ok_or("usage: door-call call DEST PATH IFACE METHOD ...")?;
    let session = Connection::session().await?;
    let runtime = keyring::door::runtime().ok_or("no runtime folder")?;
    match destination {
        keyring::NAME => {
            let owner = keyring::door::connection(&session, &runtime, || {}).await?;
            vault::call(&owner, method, args).await
        }
        clipboard::NAME => {
            let owner = clipboard::connection(&session, &runtime, || {}).await?;
            history::call(&owner, method, args).await
        }
        printing_service::NAME => {
            let owner = printing_service::connection(&session, &runtime, || {}).await?;
            printing::call(&owner, method, args).await
        }
        backup_watch::NAME => {
            let owner = backup_watch::connection(&session, &runtime, || {}).await?;
            watch::call(&owner, method).await
        }
        other => Err(format!("{other} is not a service this tool comes in at").into()),
    }
}
