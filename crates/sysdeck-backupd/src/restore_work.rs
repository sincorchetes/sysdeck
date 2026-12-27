//! The work behind the methods of `org.sysdeck.Backups1.Restore`: who is asking, the lists, and the
//! blocking restore. The methods themselves are in `restore_service`, which is thin.

use std::path::Path;
use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require, require_for};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{RestoreRequest, TreeRequest};
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RESTORE, BACKUPS_RESTORE_ROOT};

use zbus::{Connection, fdo, message::Header, names::BusName};

/// The file of accounts, where the main group of a user is.
const ACCOUNTS: &str = "/etc/passwd";

use crate::restore_parts::{
    EntryRow, Person, SnapshotRow, denied, hex64, kind_word, main_group_of, shaped,
};
use crate::{
    places::Place,
    restore_error::{RestoreError, unavailable},
    restore_service::RestoreService,
    restores::Restores,
};

impl<S, A, J> RestoreService<S, A, J>
where
    S: Restores + Send + Sync,
    A: Authorizer + Send + Sync,
    J: Journal + Send + Sync,
{
    pub(crate) async fn note(
        &self,
        connection: &Connection,
        header: &Header<'_>,
        what: &str,
        outcome: &Result<(), &RestoreError>,
    ) {
        let outcome: fdo::Result<()> = match outcome {
            Ok(()) => Ok(()),
            Err(error) => Err(fdo::Error::Failed(error.word().to_owned())),
        };
        note_request(self.journal.as_ref(), connection, header, what, 0, &outcome).await;
    }

    /// The user and the group of the caller, as the bus says them, if they are a person's.
    pub(crate) async fn who(
        &self,
        connection: &Connection,
        header: &Header<'_>,
    ) -> Result<Person, RestoreError> {
        let refused = || RestoreError::Refused("a restore is for a person".into());
        let sender = header.sender().ok_or_else(refused)?.clone();
        let bus = fdo::DBusProxy::new(connection)
            .await
            .map_err(|_| refused())?;
        let credentials = bus
            .get_connection_credentials(BusName::Unique(sender))
            .await
            .map_err(|_| refused())?;
        let uid = credentials.unix_user_id().ok_or_else(refused)?;
        let groups = credentials.unix_group_ids().cloned().unwrap_or_default();
        let main = main_group_of(Path::new(ACCOUNTS), uid);
        self.people.person(uid, &groups, main).ok_or_else(refused)
    }

    pub(crate) async fn snapshots(
        &self,
        interactive: bool,
        header: &Header<'_>,
    ) -> Result<(Vec<SnapshotRow>, bool), RestoreError> {
        require(&self.authorizer, header, ACTION_BACKUPS_READ, interactive)
            .await
            .map_err(denied)?;
        let list = self
            .restores
            .snapshots()
            .await
            .map_err(|_| unavailable())?
            .map_err(RestoreError::from)?;
        let rows = list
            .rows
            .into_iter()
            .map(|r| {
                (
                    r.id,
                    r.time,
                    r.host,
                    r.path,
                    u32::try_from(r.paths).unwrap_or(u32::MAX),
                )
            })
            .collect();
        Ok((rows, list.truncated))
    }

    pub(crate) async fn tree(
        &self,
        snapshot: String,
        path: String,
        interactive: bool,
        header: &Header<'_>,
    ) -> Result<(Vec<EntryRow>, bool, u32), RestoreError> {
        hex64(&snapshot)?;
        let request = TreeRequest { snapshot, path };
        shaped(&request.encode())?;
        require(&self.authorizer, header, ACTION_BACKUPS_READ, interactive)
            .await
            .map_err(denied)?;
        let list = self
            .restores
            .tree(&request)
            .await
            .map_err(|_| unavailable())?
            .map_err(RestoreError::from)?;
        let rows = list
            .rows
            .into_iter()
            .map(|r| {
                (
                    kind_word(r.kind).to_owned(),
                    r.size,
                    r.id.unwrap_or_default(),
                    r.name,
                )
            })
            .collect();
        Ok((rows, list.truncated, list.hidden))
    }

    /// Everything that is checked before a restore may go, in the order that makes what is refused
    /// leave nothing: the shape of what was asked, who is asking, polkit, the place, and only then the
    /// run. The request that comes back is the one for the class, and the place is held by whoever
    /// holds it until the restore is over.
    pub(crate) async fn admitted(
        &self,
        snapshot: &str,
        path: String,
        id: String,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<(RestoreRequest, Place, u64), RestoreError> {
        hex64(snapshot)?;
        hex64(&id)?;
        let person = self.who(connection, header).await?;
        // The request as the class will read it, with a run that is not the one that will be used: what
        // does not fit is refused before anybody is asked or anything is spent.
        let mut request = RestoreRequest {
            run: RunId::new(0),
            snapshot: snapshot.to_owned(),
            id,
            uid: person.uid,
            gid: person.gid,
            path,
        };
        shaped(&request.encode())?;
        let about = Details::none()
            .with("path", &request.path)
            .with("snapshot", snapshot);
        let action = ACTION_BACKUPS_RESTORE;
        require_for(&self.authorizer, header, action, &about, interactive)
            .await
            .map_err(denied)?;
        let place = self.places.take(person.uid)?;
        // Only now is the run made, from the system, so that what is refused leaves nothing.
        let run =
            (self.run)().ok_or_else(|| RestoreError::Failed("no run could be made".into()))?;
        request.run = RunId::new(run);
        Ok((request, place, run))
    }
}

/// Where the restore is delivered: the folder of the person, named by the run.
pub(crate) fn folder_of(request: &RestoreRequest) -> String {
    format!("{BACKUPS_RESTORE_ROOT}/{}/{}", request.uid, request.run)
}
