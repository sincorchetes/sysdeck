//! The courier of this machine: BlueZ on the system bus to find the devices, and BlueZ's
//! OBEX service on the session bus to send to them. The connections are made the first time
//! they are needed, so a panel nobody sends from never touches either bus.

use std::path::PathBuf;

use futures_util::future::BoxFuture;
use tokio::sync::{OnceCell, mpsc};
use zbus::{Connection, fdo};

use super::{
    Cancel, Courier, MAX_ADDRESSES, MAX_BODY, MAX_FILES, MAX_SUBJECT, Mail, Peer, Step, Trouble,
    bluetooth, email, obex, open, valid_address, valid_email,
};

#[derive(Default)]
pub struct Bus {
    system: OnceCell<Connection>,
    session: OnceCell<Connection>,
}

impl Bus {
    pub fn new() -> Self {
        Self::default()
    }

    async fn system(&self) -> Result<&Connection, Trouble> {
        self.system
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(e.to_string()))
    }

    async fn session(&self) -> Result<&Connection, Trouble> {
        self.session
            .get_or_try_init(Connection::session)
            .await
            .map_err(|e| Trouble::Other(e.to_string()))
    }
}

impl Courier for Bus {
    fn devices(&self) -> BoxFuture<'_, Result<Vec<Peer>, Trouble>> {
        Box::pin(async move { bluetooth::devices(self.system().await?).await })
    }

    fn send(
        &self,
        peer: Peer,
        files: Vec<PathBuf>,
        steps: mpsc::Sender<Step>,
        cancel: Cancel,
    ) -> BoxFuture<'_, Result<usize, Trouble>> {
        Box::pin(async move {
            check(&peer, &files)?;
            let patience = obex::Patience::default();
            let session = self.session().await?;
            obex::send(session, &peer, &files, &steps, &cancel, &patience).await
        })
    }

    fn email(&self, mail: Mail, files: Vec<PathBuf>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            check_files(&files)?;
            check_mail(&mail)?;
            let session = self.session().await?;
            email::compose(email::TO_ANSWER, session, &mail, &files).await
        })
    }

    fn open(&self, path: PathBuf, choose: bool) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            check_files(std::slice::from_ref(&path))?;
            let session = self.session().await?;
            open::open(open::TO_ANSWER, session, &path, choose).await
        })
    }
}

/// What is asked is checked again here, whatever the panel did: the address is what is
/// handed to BlueZ, and every file must be a regular file with a full path.
fn check(peer: &Peer, files: &[PathBuf]) -> Result<(), Trouble> {
    if !valid_address(&peer.address) {
        return Err(invalid("the address of the device is not valid"));
    }
    check_files(files)
}

fn check_files(files: &[PathBuf]) -> Result<(), Trouble> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(invalid("there are too many files, or none"));
    }
    for file in files {
        let regular = std::fs::symlink_metadata(file).is_ok_and(|m| m.is_file());
        if !file.is_absolute() || !regular {
            return Err(invalid("only regular files can be sent or opened"));
        }
    }
    Ok(())
}

/// The message is bounded, and what is written in it is text.
fn check_mail(mail: &Mail) -> Result<(), Trouble> {
    let fits = |text: &str, most: usize| text.len() <= most && !text.chars().any(char::is_control);
    let addresses = [&mail.to, &mail.cc, &mail.bcc]
        .iter()
        .all(|list| list.len() <= MAX_ADDRESSES && list.iter().all(|a| valid_email(a)));
    if addresses && fits(&mail.subject, MAX_SUBJECT) && fits(&mail.body, MAX_BODY) {
        Ok(())
    } else {
        Err(invalid("the message is not valid"))
    }
}

fn invalid(reason: &str) -> Trouble {
    Trouble::Other(reason.to_owned())
}

/// The service that was being talked to.
#[derive(Debug, Clone, Copy)]
pub(super) enum Service {
    Bluez,
    Obex,
    Portal,
}

/// Sorts a failure of D-Bus into what the user can do about it.
pub(super) fn trouble(error: &zbus::Error, service: Service) -> Trouble {
    if service_is_missing(error) {
        return match service {
            Service::Bluez => Trouble::NoBluetooth,
            Service::Obex => Trouble::NoObex,
            Service::Portal => Trouble::NoPortal,
        };
    }
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => {
            Trouble::Other(message.clone())
        }
        zbus::Error::MethodError(name, _, _) => {
            Trouble::Other(name.rsplit('.').next().unwrap_or(name.as_str()).to_owned())
        }
        other => Trouble::Other(other.to_string()),
    }
}

/// Whether the bus says nobody serves the name asked for: that is how a service that is not
/// installed or not running looks, as a typed error or as a plain answer of the bus.
fn service_is_missing(error: &zbus::Error) -> bool {
    match error {
        zbus::Error::FDO(e) => matches!(
            **e,
            fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
