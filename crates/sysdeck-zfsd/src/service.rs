//! The `org.sysdeck.Zfs1` D-Bus object: one method, `Run`, that takes the words of a request.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    wire::ACTION_ZFS_READ,
    zfs::{Invalid, Passphrase, Request},
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::worker::Worker;

pub struct ZfsService<W, A, J> {
    worker: W,
    authorizer: A,
    journal: J,
}

impl<W, A, J> ZfsService<W, A, J> {
    pub fn new(worker: W, authorizer: A, journal: J) -> Self {
        Self {
            worker,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Zfs1")]
impl<W, A, J> ZfsService<W, A, J>
where
    W: Worker + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Does what the words say and gives the listing as it is afterwards.
    async fn run(
        &self,
        fields: Vec<String>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        // A passphrase is only taken in a pipe: a message would hand it to the bus daemon.
        let request = Request::from_fields(&fields).and_then(|request| {
            if request.secret().is_some() {
                Err(Invalid("passphrase"))
            } else {
                Ok(request)
            }
        });
        self.answer(request, interactive, &header, connection).await
    }

    /// The same for a request that has a passphrase, which comes in a pipe (a file descriptor)
    /// that the caller has written and closed, and not in the message. The message is the one
    /// thing the bus daemon sees, and it holds no secret.
    async fn run_with_secret(
        &self,
        fields: Vec<String>,
        secret: zbus::OwnedFd,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let request = match Passphrase::from_pipe(secret.into()) {
            Some(secret) => Request::from_bus(&fields, &secret),
            None => Err(Invalid("passphrase")),
        };
        self.answer(request, interactive, &header, connection).await
    }
}

impl<W: Worker, A: Authorizer, J: Journal> ZfsService<W, A, J> {
    /// Decides and notes it, whichever way the request came.
    async fn answer(
        &self,
        request: Result<Request, Invalid>,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> fdo::Result<Vec<String>> {
        let what = match &request {
            Ok(request) => request.describe(),
            Err(_) => "a zfs request that cannot be".to_owned(),
        };
        let result = self.decide(request, interactive, header).await;
        let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
        note_request(&self.journal, connection, header, &what, 0, &outcome).await;
        result
    }

    /// What cannot be asked is refused before polkit; then polkit; then ZFS. The request is
    /// noted either way.
    async fn decide(
        &self,
        request: Result<Request, Invalid>,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<Vec<String>> {
        let request = request
            .map_err(|Invalid(part)| fdo::Error::InvalidArgs(format!("not allowed: {part}")))?;
        let action = request.action();
        // A change says which it is, as the journal does: no passphrase is in it. A read has
        // nothing to tell apart.
        let about = if action == ACTION_ZFS_READ {
            Details::none()
        } else {
            Details::none().with("change", request.describe())
        };
        require_for(&self.authorizer, header, action, &about, interactive).await?;
        self.worker.ask(&request).await.map_err(fdo::Error::Failed)
    }
}
