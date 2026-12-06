//! Composing an email with the files attached, through the portal (`org.freedesktop.portal.
//! Email`, on the session bus): the portal opens the user's mail client with the message
//! ready, and nothing is sent until the user does it. The files go as open file descriptors,
//! so the mail client reads exactly what was opened here, whatever happens to the path.

use std::{
    fs::OpenOptions,
    os::{fd::OwnedFd, unix::fs::OpenOptionsExt},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use futures_util::StreamExt;
use rustix::fs::OFlags;
use tokio::time::timeout;
use zbus::{Connection, Fd, MatchRule, MessageStream, OwnedVariant, Proxy, Variant, message::Type};

use super::{
    Mail, Trouble,
    bus::{Service, trouble},
};

pub(super) const SERVICE: &str = "org.freedesktop.portal.Desktop";
pub(super) const PATH: &str = "/org/freedesktop/portal/desktop";
const EMAIL: &str = "org.freedesktop.portal.Email";
const REQUEST: &str = "org.freedesktop.portal.Request";
pub(super) const REQUESTS: &str = "/org/freedesktop/portal/desktop/request";
/// How long the portal has to say the mail client was opened (or not).
pub(super) const TO_ANSWER: Duration = Duration::from_secs(120);
/// Signals kept while waiting, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: std::num::NonZeroUsize = std::num::NonZeroUsize::new(64).unwrap();

/// What makes one request different from another of this process.
pub(super) static REQUESTS_MADE: AtomicU64 = AtomicU64::new(0);

/// Opens the mail client with `mail` and `files` attached. `Ok` means the client was opened.
pub(super) async fn compose(
    wait: Duration,
    connection: &Connection,
    mail: &Mail,
    files: &[PathBuf],
) -> Result<(), Trouble> {
    let attachments = open_all(files)?;
    let token = format!(
        "sysdeck{}_{}",
        std::process::id(),
        REQUESTS_MADE.fetch_add(1, Ordering::Relaxed)
    );
    let answers = answers(connection).await?;
    let options = options(mail, attachments, &token);
    let handle: zbus::OwnedObjectPath = Proxy::new(connection, SERVICE, PATH, EMAIL)
        .await
        .map_err(|e| trouble(&e, Service::Portal))?
        .call("ComposeEmail", &("", options))
        .await
        .map_err(|e| trouble(&e, Service::Portal))?;
    if !handle.as_str().starts_with(REQUESTS) {
        return Err(Trouble::Other(format!(
            "not a request of the portal: {handle}"
        )));
    }
    wait_for(answers, handle.as_str(), wait, Trouble::NoMailClient).await
}

/// Every answer of the portal to a request of this connection, from now on.
pub(super) async fn answers(connection: &Connection) -> Result<MessageStream, Trouble> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)
        .path_namespace(REQUESTS)
        .interface(REQUEST)
        .member("Response")
        .build()
        .map_err(|e| Trouble::Other(e.to_string()))?;
    MessageStream::for_match_rule(rule, connection, Some(QUEUED_SIGNALS))
        .await
        .map_err(|e| trouble(&e, Service::Portal))
}

/// The answer to the request at `handle`: 0 is that the mail client was opened, 1 that the
/// user gave up, and anything else that it could not be.
pub(super) async fn wait_for(
    mut answers: MessageStream,
    handle: &str,
    wait: Duration,
    other: Trouble,
) -> Result<(), Trouble> {
    let waiting = async {
        while let Some(Ok(message)) = answers.next().await {
            if message.header().path().map(|p| p.as_str()) != Some(handle) {
                continue;
            }
            let body: Result<(u32, std::collections::HashMap<String, OwnedVariant>), _> =
                message.body().deserialize();
            return match body {
                Ok((0, _)) => Ok(()),
                Ok((1, _)) => Err(Trouble::Cancelled),
                Ok(_) => Err(other),
                Err(error) => Err(Trouble::Other(error.to_string())),
            };
        }
        Err(Trouble::Other("the portal went away".into()))
    };
    timeout(wait, waiting)
        .await
        .unwrap_or_else(|_| Err(Trouble::Other("the portal did not answer".into())))
}

fn options(
    mail: &Mail,
    attachments: Vec<OwnedFd>,
    token: &str,
) -> std::collections::HashMap<&'static str, Variant<'static>> {
    let fds: Vec<Fd<'static>> = attachments.into_iter().map(Fd::from).collect();
    let mut options = std::collections::HashMap::from([
        ("handle_token", Variant::from(token.to_owned())),
        ("subject", Variant::from(mail.subject.clone())),
        ("body", Variant::from(mail.body.clone())),
        ("attachment_fds", Variant::from(fds)),
    ]);
    for (name, list) in [
        ("addresses", &mail.to),
        ("cc", &mail.cc),
        ("bcc", &mail.bcc),
    ] {
        if !list.is_empty() {
            options.insert(name, Variant::from(list.clone()));
        }
    }
    options
}

/// Opens each file for reading, never following a link and never waiting on a pipe, and
/// checks that what was opened is a regular file.
pub(super) fn open_all(files: &[PathBuf]) -> Result<Vec<OwnedFd>, Trouble> {
    files
        .iter()
        .map(|path| {
            let flags = i32::try_from((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits()).unwrap_or(0);
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(flags)
                .open(path)
                .map_err(|e| Trouble::Other(format!("{}: {e}", path.display())))?;
            let regular = file.metadata().is_ok_and(|m| m.is_file());
            if regular {
                Ok(OwnedFd::from(file))
            } else {
                Err(Trouble::Other("only regular files can be attached".into()))
            }
        })
        .collect()
}

#[cfg(test)]
mod fake;
#[cfg(test)]
mod tests;
