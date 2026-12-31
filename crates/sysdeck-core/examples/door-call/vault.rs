//! The calls of the keyring (`org.sysdeck.Keyring1`) that the tests make.

use std::collections::HashMap;

use sysdeck_core::keyring::{KeyringProxy, Row};
use zbus::Connection;

use super::{Failure, descriptor, quoted, text, unit};

/// `method` with `args` (`args[0]` is the signature, as `busctl` takes it) on `owner`.
pub async fn call(owner: &Connection, method: &str, args: &[String]) -> Result<String, Failure> {
    let keyring = KeyringProxy::new(owner).await?;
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
fn list(rows: Vec<Row>) -> String {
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
