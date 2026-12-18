//! What the panel asks of the service, and how it reads what it answers.

use std::collections::HashMap;

use sysdeck_core::keyring::{KeyringProxy, batch, pipe};
use zbus::{Connection, OwnedFd};

mod source;

use crate::{
    import::{self, Tried},
    job::{Command, Done, Failure},
    model::{Snapshot, Vault},
    secret::Secret,
};

impl Failure {
    /// What the service said, by the name of its error.
    pub fn of(error: &zbus::Error) -> Self {
        let name = match error {
            zbus::Error::MethodError(name, _, _) => name.as_str(),
            zbus::Error::InputOutput(_) => return Self::NoService,
            zbus::Error::FDO(error) => {
                return match **error {
                    zbus::fdo::Error::ServiceUnknown(_)
                    | zbus::fdo::Error::NameHasNoOwner(_)
                    | zbus::fdo::Error::NoReply(_)
                    | zbus::fdo::Error::Disconnected(_) => Self::NoService,
                    _ => Self::Other(error.to_string()),
                };
            }
            other => return Self::Other(other.to_string()),
        };
        match name.rsplit('.').next().unwrap_or_default() {
            "ServiceUnknown" | "NameHasNoOwner" | "NoReply" => Self::NoService,
            "NoVault" => Self::NoVault,
            "Exists" => Self::Exists,
            "Locked" => Self::Locked,
            "Password" => Self::Password,
            "Missing" => Self::Missing,
            "LastSlot" => Self::LastSlot,
            "Changed" => Self::Changed,
            "Invalid" => Self::Invalid,
            _ => Self::Other(name.to_owned()),
        }
    }
}

impl From<zbus::Error> for Failure {
    fn from(error: zbus::Error) -> Self {
        Self::of(&error)
    }
}

fn fd(secret: &str) -> Result<OwnedFd, Failure> {
    pipe::give(secret)
        .map(Into::into)
        .map_err(|_| Failure::Invalid)
}

fn read_fd(fd: OwnedFd) -> Result<Secret, Failure> {
    let text = pipe::take(fd.into()).map_err(|_| Failure::Invalid)?;
    Ok(Secret::new(text.as_str()))
}

/// How things are now: what the service says of the vault, and, if it is open, the entries and
/// the codes. Neither asking counts as someone using it.
pub async fn read(connection: &Connection) -> Result<Snapshot, Failure> {
    let keyring = KeyringProxy::new(connection).await?;
    let (exists, unlocked) = keyring.status().await?;
    let vault = Vault::of(exists, unlocked);
    // Read from the header of the file: nothing is derived, and it can be said while locked.
    let login_slot = exists
        && keyring
            .slots()
            .await
            .is_ok_and(|slots| slots.iter().any(|slot| slot == "login"));
    if vault != Vault::Unlocked {
        return Ok(Snapshot::locked(vault, login_slot));
    }
    let rows = match keyring.list().await {
        Ok(rows) => rows,
        // It locked between the two questions.
        Err(error) if Failure::of(&error) == Failure::Locked => {
            return Ok(Snapshot::locked(Vault::Locked, login_slot));
        }
        Err(error) => return Err(error.into()),
    };
    let mut codes = HashMap::new();
    for (id, ..) in rows.iter().filter(|row| row.1 == "totp") {
        if let Ok(code) = keyring.code(id).await {
            codes.insert(id.clone(), code);
        }
    }
    Ok(Snapshot::from_rows(rows, codes, login_slot))
}

pub async fn run(connection: &Connection, command: Command) -> Result<Done, Failure> {
    let keyring = KeyringProxy::new(connection).await?;
    match command {
        Command::Refresh => Ok(Done::Refreshed),
        Command::Touch => keyring
            .touch()
            .await
            .map(|()| Done::Refreshed)
            .map_err(Into::into),
        Command::Create { password, login } => {
            let slot = if login { "login" } else { "own" };
            keyring
                .create_with_slot(slot, fd(password.as_str())?)
                .await?;
            Ok(Done::Created)
        }
        Command::SetLoginSlot(password) => {
            keyring.set_login_slot(fd(password.as_str())?).await?;
            Ok(Done::LoginSlotSet)
        }
        Command::RemoveLoginSlot => {
            keyring.remove_login_slot().await?;
            Ok(Done::LoginSlotRemoved)
        }
        Command::Unlock(password) => {
            keyring.unlock(fd(password.as_str())?).await?;
            Ok(Done::Unlocked)
        }
        Command::Lock => {
            keyring.lock().await?;
            Ok(Done::Locked)
        }
        Command::SetPassword(password) => {
            keyring.set_password(fd(password.as_str())?).await?;
            Ok(Done::PasswordSet)
        }
        Command::Add { kind, fields } => {
            let secret = fields.secret.unwrap_or_default();
            let notes = fields.notes.unwrap_or_default();
            let attributes = fields.attributes.into_iter().collect();
            keyring
                .add(
                    &kind,
                    &fields.name,
                    attributes,
                    fd(secret.as_str())?,
                    fd(notes.as_str())?,
                )
                .await?;
            Ok(Done::Added(fields.name))
        }
        Command::Change { id, fields } => change(&keyring, &id, fields).await,
        Command::ReadImport {
            path,
            password,
            key_file,
            confirmed,
        } => {
            let rows = keyring.list().await?;
            let held = Snapshot::from_rows(rows, HashMap::new(), false).items;
            let again = path.clone();
            let read = tokio::task::spawn_blocking(move || {
                let typed = password.as_ref().map(Secret::as_str);
                import::prepare(&path, &held, typed, &key_file, confirmed)
            })
            .await
            .map_err(|e| Failure::Other(e.to_string()))?;
            read.map(|preview| Done::Prepared(Box::new(preview)))
                .map_err(|refused| refusal(refused, again, confirmed))
        }
        Command::Export { path, password } => export(connection, &keyring, path, password).await,
        Command::Import { items } => {
            let bytes = batch::encode(&items).map_err(|_| Failure::Invalid)?;
            let pipe = pipe::stream(bytes).map_err(|_| Failure::Invalid)?;
            let (added, replaced) = keyring.add_many(pipe.into()).await?;
            Ok(Done::Imported { added, replaced })
        }
        Command::Delete { id, name } => {
            keyring.delete(&id).await?;
            Ok(Done::Deleted(name))
        }
        Command::Copy { id, name, code } => {
            let text = if code {
                Secret::new(keyring.code(&id).await?.0)
            } else {
                read_fd(keyring.get_secret(&id).await?)?
            };
            Ok(Done::Copied { name, text })
        }
    }
}

/// What the panel is told when a file is not read.
fn refusal(refused: import::Refused, path: String, confirmed: bool) -> Failure {
    let asks = |tried| Failure::NeedsPassword {
        path: path.clone(),
        tried,
        confirmed,
    };
    match refused {
        import::Refused::NeedsPassword => asks(Tried::Nothing),
        import::Refused::WrongPassword => asks(Tried::Wrong),
        import::Refused::WrongOrDamaged => asks(Tried::WrongOrDamaged),
        import::Refused::Heavy { memory_mib, lanes } => Failure::Heavy {
            path,
            memory_mib,
            lanes,
        },
        import::Refused::Other(reason) => Failure::Import(reason),
    }
}

/// A change that leaves the secret or the notes empty keeps what the entry has.
async fn change(
    keyring: &KeyringProxy<'_>,
    id: &str,
    fields: crate::job::Fields,
) -> Result<Done, Failure> {
    let secret = match fields.secret {
        Some(secret) => secret,
        None => read_fd(keyring.get_secret(id).await?)?,
    };
    let notes = match fields.notes {
        Some(notes) => notes,
        None => read_fd(keyring.get_notes(id).await?)?,
    };
    let attributes = fields.attributes.into_iter().collect();
    keyring
        .change(
            id,
            &fields.name,
            attributes,
            fd(secret.as_str())?,
            fd(notes.as_str())?,
        )
        .await?;
    Ok(Done::Changed(fields.name))
}

/// Every entry of the keyring with its secret and notes, written as a KDBX file. The entries of
/// NetworkManager are not part of it: they are the agent's.
async fn export(
    connection: &Connection,
    keyring: &KeyringProxy<'_>,
    path: String,
    password: Secret,
) -> Result<Done, Failure> {
    let source = source::Source::of(connection, keyring).await?;
    let mut records = Vec::new();
    for (id, kind, name, attributes) in source.list().await? {
        if kind == "network" {
            continue;
        }
        let secret = read_fd(source.secret(&id).await?)?;
        let notes = read_fd(source.notes(&id).await?)?;
        records.push(sysdeck_export::Record {
            kind,
            name,
            attributes: attributes.into_iter().collect(),
            secret: zeroize::Zeroizing::new(secret.as_str().to_owned()),
            notes: zeroize::Zeroizing::new(notes.as_str().to_owned()),
        });
    }
    let written = tokio::task::spawn_blocking(move || {
        crate::export::write(
            &path,
            &records,
            password.as_str(),
            sysdeck_export::Cost::default(),
        )
    })
    .await
    .map_err(|e| Failure::Other(e.to_string()))?;
    written
        .map(|count| Done::Exported { count })
        .map_err(Failure::Export)
}
