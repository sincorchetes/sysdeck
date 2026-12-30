//! An owner of the keyring for the virtual machine tests, installed there under the name of an
//! owner (`/opt/owner/sysdeck`): it comes in at the door of the keyring and makes one call, with
//! the arguments and the output of `busctl call`, for the methods the tests use. The tests used a
//! copy of `busctl` while the owners called the keyring on the bus; the door is no bus
//! (`docs/design/keyring.md`, "The door"). Not installed by any package.
//!
//!   door-call [--user] [--timeout=N] call DEST PATH IFACE METHOD [SIGNATURE ARGS...]
//!
//! A descriptor argument (`h N`) is the file the program was given as `N`, opened again through
//! `/proc/self/fd`, which is how a pipe of the shell is read without holding its number.

use std::{collections::HashMap, fs::File, process::ExitCode};

use sysdeck_core::keyring::{KeyringProxy, door};
use zbus::Connection;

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

/// The method and what follows it, past the options and the destination, path and interface.
fn method_of(words: &[String]) -> Option<(&str, &[String])> {
    let at = words.iter().position(|word| word == "call")?;
    let (method, rest) = words.get(at + 4..)?.split_first()?;
    Some((method.as_str(), rest))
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

async fn run(words: &[String]) -> Result<String, Failure> {
    let (method, args) =
        method_of(words).ok_or("usage: door-call call DEST PATH IFACE METHOD ...")?;
    let session = Connection::session().await?;
    let runtime = door::runtime().ok_or("no runtime folder")?;
    let owner = door::connection(&session, &runtime, || {}).await?;
    let keyring = KeyringProxy::new(&owner).await?;
    // `args[0]` is the signature, as `busctl` takes it.
    Ok(match method {
        "Status" => {
            let (exists, open) = keyring.status().await?;
            format!("bb {exists} {open}")
        }
        "Slots" => {
            let slots = keyring.slots().await?;
            let said: Vec<String> = slots.iter().map(|slot| quoted(slot)).collect();
            format!("as {} {}", slots.len(), said.join(" "))
        }
        "Create" => unit(keyring.create(descriptor(args.get(1))?).await?),
        "Unlock" => unit(keyring.unlock(descriptor(args.get(1))?).await?),
        "SetLoginSlot" => unit(keyring.set_login_slot(descriptor(args.get(1))?).await?),
        "Lock" => unit(keyring.lock().await?),
        "Touch" => unit(keyring.touch().await?),
        "UnlockWithPrompt" => unit(keyring.unlock_with_prompt().await?),
        "List" => list(keyring.list().await?),
        "Code" => {
            let (code, seconds) = keyring.code(text(args, 1)?).await?;
            format!("su {} {seconds}", quoted(&code))
        }
        "Add" => add(&keyring, args).await?,
        other => return Err(format!("{other} is not a method this tool calls").into()),
    })
}

fn unit((): ()) -> String {
    String::new()
}

/// `Add ssa{ss}hh KIND NAME COUNT [KEY VALUE]... SECRET NOTES`.
async fn add(keyring: &KeyringProxy<'_>, args: &[String]) -> Result<String, Failure> {
    let (kind, name) = (text(args, 1)?, text(args, 2)?);
    let count: usize = text(args, 3)?.parse()?;
    let mut attributes = HashMap::new();
    for pair in 0..count {
        let at = 4 + 2 * pair;
        attributes.insert(text(args, at)?.to_owned(), text(args, at + 1)?.to_owned());
    }
    let at = 4 + 2 * count;
    let (secret, notes) = (descriptor(args.get(at))?, descriptor(args.get(at + 1))?);
    let id = keyring.add(kind, name, attributes, secret, notes).await?;
    Ok(format!("s {}", quoted(&id)))
}

/// `a(sssa{ss}) N "id" "kind" "name" M "key" "value"...`, as `busctl` writes it.
fn list(rows: Vec<sysdeck_core::keyring::Row>) -> String {
    let mut said = format!("a(sssa{{ss}}) {}", rows.len());
    for (id, kind, name, attributes) in rows {
        said.push_str(&format!(
            " {} {} {} {}",
            quoted(&id),
            quoted(&kind),
            quoted(&name),
            attributes.len()
        ));
        for (key, value) in attributes {
            said.push_str(&format!(" {} {}", quoted(&key), quoted(&value)));
        }
    }
    said
}
