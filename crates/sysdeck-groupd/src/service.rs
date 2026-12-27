//! The `org.sysdeck.Groups1` D-Bus object.

use std::io;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    group_file::{Edit, Refusal},
    wire::ACTION_GROUPS,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::files::{Disk, Failure};

pub struct GroupService<A, J> {
    disk: Disk,
    authorizer: A,
    journal: J,
}

impl<A, J> GroupService<A, J> {
    pub fn new(disk: Disk, authorizer: A, journal: J) -> Self {
        Self {
            disk,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Groups1")]
impl<A, J> GroupService<A, J>
where
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Makes a group, with the first free number from 1000. `interactive` allows asking the user
    /// to authenticate. Every request, refused ones included, is written to the journal.
    async fn create_group(
        &self,
        name: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!("create group {}", printable(&name));
        self.run(
            Edit::Create { name },
            &what,
            interactive,
            &header,
            connection,
        )
        .await
    }

    /// Deletes a group that was made here (a number of 1000 or more that nobody has as theirs).
    async fn delete_group(
        &self,
        name: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!("delete group {}", printable(&name));
        self.run(
            Edit::Delete { name },
            &what,
            interactive,
            &header,
            connection,
        )
        .await
    }

    /// Puts a person in a group of the ordinary ones, or one made here.
    async fn add_member(
        &self,
        group: String,
        user: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!("add {} to group {}", printable(&user), printable(&group));
        self.run(
            Edit::Add { group, user },
            &what,
            interactive,
            &header,
            connection,
        )
        .await
    }

    /// Takes a person out of a group of the ordinary ones, or one made here.
    async fn remove_member(
        &self,
        group: String,
        user: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!(
            "remove {} from group {}",
            printable(&user),
            printable(&group)
        );
        self.run(
            Edit::Remove { group, user },
            &what,
            interactive,
            &header,
            connection,
        )
        .await
    }
}

impl<A: Authorizer, J: Journal> GroupService<A, J> {
    /// What cannot be done is refused before polkit is asked; then polkit; then the change,
    /// checked once more against the files as they are by then. The request is noted either way.
    async fn run(
        &self,
        edit: Edit,
        what: &str,
        interactive: bool,
        header: &Header<'_>,
        connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.decide(&edit, what, interactive, header).await;
        note_request(&self.journal, connection, header, what, 0, &result).await;
        result
    }

    /// Polkit is told which change it is with the line that goes to the journal: by then the
    /// names in it have passed the rules.
    async fn decide(
        &self,
        edit: &Edit,
        what: &str,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        self.disk.check(edit).map_err(failed)?;
        let about = Details::none().with("change", what);
        require_for(&self.authorizer, header, ACTION_GROUPS, &about, interactive).await?;
        self.disk.apply(edit).map_err(failed)
    }
}

fn failed(failure: Failure) -> fdo::Error {
    match failure {
        Failure::Refused(refusal) => refused(refusal),
        Failure::Io(error) => match error.kind() {
            io::ErrorKind::PermissionDenied => fdo::Error::AccessDenied(
                "the group files have lost the group of sysdeck: run \
                 systemd-tmpfiles --create sysdeck.conf"
                    .into(),
            ),
            io::ErrorKind::NotFound => {
                fdo::Error::FileNotFound("the group files are not there".into())
            }
            _ => fdo::Error::Failed(error.to_string()),
        },
    }
}

fn refused(refusal: Refusal) -> fdo::Error {
    match refusal {
        Refusal::Name => fdo::Error::InvalidArgs("that is not a name a group can have".into()),
        Refusal::NoUser => fdo::Error::InvalidArgs("that is not a person of this machine".into()),
        Refusal::Exists => fdo::Error::FileExists("there is already a group of that name".into()),
        Refusal::Missing => fdo::Error::FileNotFound("there is no such group".into()),
        Refusal::System => fdo::Error::AccessDenied("only a group made here can be deleted".into()),
        Refusal::NotAllowed => fdo::Error::AccessDenied(
            "the members of that group are not changed from here: it is not one of the \
             ordinary groups, or it is worth root"
                .into(),
        ),
        Refusal::InUse => fdo::Error::Failed("someone has that group as their main one".into()),
        Refusal::AlreadyMember => fdo::Error::InvalidArgs("they are already in that group".into()),
        Refusal::NotMember => fdo::Error::InvalidArgs("they are not in that group".into()),
        Refusal::Limit => fdo::Error::LimitsExceeded("a limit was reached".into()),
        Refusal::Malformed => fdo::Error::Failed(
            "the group file is not what sysdeck expects, so nothing was changed".into(),
        ),
    }
}

/// What the caller gave, as something safe to put in the journal.
fn printable(text: &str) -> String {
    text.chars()
        .take(100)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}
