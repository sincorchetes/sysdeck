//! The `org.sysdeck.Zfs1` D-Bus object: one method, `Run`, that takes the words of a request.

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, require};
use sysdeck_core::zfs::{Invalid, Request};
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
        let request = Request::from_fields(&fields);
        let what = match &request {
            Ok(request) => request.describe(),
            Err(_) => "a zfs request that cannot be".to_owned(),
        };
        let result = self.decide(request, interactive, &header).await;
        let outcome = result.as_ref().map(|_| ()).map_err(Clone::clone);
        note_request(&self.journal, connection, &header, &what, 0, &outcome).await;
        result
    }
}

impl<W: Worker, A: Authorizer, J: Journal> ZfsService<W, A, J> {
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
        require(&self.authorizer, header, action, interactive).await?;
        self.worker.ask(&request).await.map_err(fdo::Error::Failed)
    }
}
