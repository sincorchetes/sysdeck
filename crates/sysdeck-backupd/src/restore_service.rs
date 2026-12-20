//! `org.sysdeck.Backups1.Restore`: what the system backups hold, listed and put back for the person
//! who asks (`docs/design/backups.md`, "Restore"). Beside the interface of the runs, on the same
//! object, and a thin front like it: the work is the class's, and this decides who is asking, whether
//! they may, whether there is room for one more, and what is said of it.
//!
//! - **Who a restore is for is taken from the bus**, never from an argument: the user id of the caller
//!   and one of their groups, and only a person (`PEOPLE_UIDS`, `PEOPLE_GIDS`) is served, before polkit
//!   is asked and before the class is. The class checks it again.
//! - **Polkit is asked, then the room, then the run is made**, and only then is the class called: what
//!   is refused makes nothing and spends nothing.
//! - **Room:** one restore for each person at a time and two in all, `Busy` at once and never a queue; a
//!   place is given back by whatever way the call ends (it is a guard that is dropped).
//! - **What a request holds is checked as the class will read it** before it is sent: a snapshot or an
//!   id that is not 64 digits would otherwise be text on a socket.
//! - **What is said:** counts, or one word of the closed list as the name of the error
//!   (`org.sysdeck.Backups1.Error.*`), and `Unavailable` for a class that could not be reached
//!   whatever the cause, which is in the journal. No name from the repository is ever in an answer or
//!   in the journal.

use std::collections::HashMap;
use std::sync::Arc;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, require};
use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{RestoreRequest, TreeRequest};
use sysdeck_core::backups::{ACTION_BACKUPS_READ, ACTION_BACKUPS_RESTORE, BACKUPS_RESTORE_ROOT};
use zbus::{Connection, fdo, interface, message::Header, names::BusName};

use crate::restore_parts::{
    EntryRow, People, Person, SnapshotRow, counts_map, denied, fresh_run, hex64, kind_word, shaped,
};
use crate::{
    places::{Place, Places},
    restore_error::{RestoreError, unavailable},
    restores::Restores,
};

pub struct RestoreService<S, A, J> {
    restores: S,
    authorizer: A,
    journal: J,
    people: People,
    places: Places,
    run: fn() -> Option<u64>,
}

impl<S, A, J> RestoreService<S, A, J> {
    pub fn new(restores: S, authorizer: A, journal: J) -> Self {
        Self {
            restores,
            authorizer,
            journal,
            people: People::of_the_system(),
            places: Places::default(),
            run: fresh_run,
        }
    }

    /// Who may be given a restore (the tests are run by a person of their own).
    #[must_use]
    pub fn with_people(mut self, people: People) -> Self {
        self.people = people;
        self
    }

    /// Where the id of a run comes from (a test wants to know it).
    #[must_use]
    pub fn with_run(mut self, run: fn() -> Option<u64>) -> Self {
        self.run = run;
        self
    }

    fn place(&self, uid: u32) -> Result<Place<'_>, RestoreError> {
        self.places.take(uid)
    }
}

#[interface(name = "org.sysdeck.Backups1.Restore")]
impl<S, A, J> RestoreService<S, A, J>
where
    S: Restores + Send + Sync + 'static,
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// The newest snapshots, and whether there were more.
    async fn list_snapshots(
        &self,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(Vec<SnapshotRow>, bool), RestoreError> {
        let result = self.snapshots(interactive, &header).await;
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, "backups list snapshots", &outcome)
            .await;
        result
    }

    /// The entries of a folder of a snapshot: kind, size, what confirms a restore of it, and the name;
    /// whether there were more, and how many were left out because their name is not plain.
    async fn list_tree(
        &self,
        snapshot: String,
        path: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(Vec<EntryRow>, bool, u32), RestoreError> {
        let result = self.tree(snapshot, path, interactive, &header).await;
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, "backups list tree", &outcome)
            .await;
        result
    }

    /// Puts what `id` confirms, at `path` of `snapshot`, into a folder of the caller: the counts, and
    /// the folder (the one above it is not listable by the person).
    async fn restore(
        &self,
        snapshot: String,
        path: String,
        id: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> Result<(HashMap<String, u64>, String), RestoreError> {
        let result = self
            .restoring(&snapshot, path, id, interactive, &header, connection)
            .await;
        let what = match &result {
            Ok((counts, _)) => format!(
                "backups restore {snapshot} -> files {} bytes {}",
                counts["files"], counts["bytes"]
            ),
            Err(error) => format!("backups restore {snapshot} -> {}", error.word()),
        };
        let outcome = result.as_ref().map(|_| ());
        self.note(connection, &header, &what, &outcome).await;
        result
    }
}

impl<S, A, J> RestoreService<S, A, J>
where
    S: Restores + Send + Sync,
    A: Authorizer + Send + Sync,
    J: Journal + Send + Sync,
{
    async fn note(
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
        note_request(&self.journal, connection, header, what, 0, &outcome).await;
    }

    /// The user and the group of the caller, as the bus says them, if they are a person's.
    async fn who(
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
        self.people.person(uid, &groups).ok_or_else(refused)
    }

    async fn snapshots(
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

    async fn tree(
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

    async fn restoring(
        &self,
        snapshot: &str,
        path: String,
        id: String,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> Result<(HashMap<String, u64>, String), RestoreError> {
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
        require(
            &self.authorizer,
            header,
            ACTION_BACKUPS_RESTORE,
            interactive,
        )
        .await
        .map_err(denied)?;
        let _place = self.place(person.uid)?;
        // Only now is the run made, from the system, so that what is refused leaves nothing.
        let run =
            (self.run)().ok_or_else(|| RestoreError::Failed("no run could be made".into()))?;
        request.run = RunId::new(run);
        let counts = self
            .restores
            .restore(&request, Arc::new(|_| {}))
            .await
            .map_err(|_| unavailable())?
            .map_err(RestoreError::from)?;
        let folder = format!("{BACKUPS_RESTORE_ROOT}/{}/{run:016x}", person.uid);
        Ok((counts_map(&counts), folder))
    }
}
