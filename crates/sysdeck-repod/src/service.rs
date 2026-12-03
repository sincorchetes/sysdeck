//! The `org.sysdeck.Repositories1` D-Bus object.

use std::io;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, require};
use sysdeck_core::{
    repository::{Family, Key, Name, Repository, edit::Changes},
    wire::ACTION_REPOSITORIES,
};
use zbus::{Connection, fdo, interface, message::Header};

use crate::files::Disk;

pub struct RepositoryService<A, J> {
    disk: Disk,
    authorizer: A,
    journal: J,
}

impl<A, J> RepositoryService<A, J> {
    pub fn new(disk: Disk, authorizer: A, journal: J) -> Self {
        Self {
            disk,
            authorizer,
            journal,
        }
    }
}

#[interface(name = "org.sysdeck.Repositories1")]
impl<A, J> RepositoryService<A, J>
where
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Adds a repository of this machine's package manager with its signing key. `suite` and
    /// `components` are apt's, and empty with dnf. `interactive` allows asking the user to
    /// authenticate. Every request, refused ones included, is written to the journal.
    #[allow(clippy::too_many_arguments)]
    async fn add_repository(
        &self,
        name: String,
        url: String,
        suite: String,
        components: Vec<String>,
        signed_metadata: bool,
        key: Vec<u8>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let checked = self
            .family()
            .and_then(|family| {
                Repository::new(family, &name, &url, &suite, &components, signed_metadata)
                    .map_err(invalid)
            })
            .and_then(|repository| Ok((repository, Key::read(&key).map_err(invalid)?)));
        let fingerprint = checked
            .as_ref()
            .map_or_else(|_| "none".to_owned(), |(_, key)| key.fingerprint());
        let what = format!(
            "add repository {} from {} with key {fingerprint}",
            printable(&name),
            printable(&url)
        );
        let result = match checked {
            Ok((repository, key)) => self.add(&repository, &key, interactive, &header).await,
            Err(error) => Err(error),
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Changes a repository that is already there (dnf): its name, its address and whether its
    /// index must be signed. An empty text leaves that as it is. Only the lines of its section
    /// change.
    #[allow(clippy::too_many_arguments)]
    async fn edit_repository(
        &self,
        id: String,
        name: String,
        url: String,
        signed_metadata: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!(
            "edit repository {}: name {:?} address {} signed index {:?}",
            printable(&id),
            printable(&name),
            printable(&url),
            printable(&signed_metadata)
        );
        let result = match changes(name, url, &signed_metadata) {
            Ok(changes) => self.edit(&id, &changes, interactive, &header).await,
            Err(error) => Err(error),
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Removes a repository that sysdeck added, with its key.
    async fn remove_repository(
        &self,
        name: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let result = self.remove(&name, interactive, &header).await;
        let what = format!("remove repository {}", printable(&name));
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<A: Authorizer, J> RepositoryService<A, J> {
    fn family(&self) -> fdo::Result<Family> {
        self.disk.family().ok_or_else(|| {
            fdo::Error::NotSupported("sysdeck adds repositories only with dnf and apt".into())
        })
    }

    /// Nothing is touched unless polkit says yes.
    async fn add(
        &self,
        repository: &Repository,
        key: &Key,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        require(&self.authorizer, header, ACTION_REPOSITORIES, interactive).await?;
        self.disk.add(repository, key).map_err(failed)
    }

    async fn edit(
        &self,
        id: &str,
        changes: &Changes,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        if self.family()? != Family::Dnf {
            return Err(fdo::Error::NotSupported(
                "sysdeck edits repositories only with dnf".into(),
            ));
        }
        // Found before anyone is asked for a password, and again when it is written.
        if !self.disk.has(id) {
            return Err(failed(io::ErrorKind::NotFound.into()));
        }
        require(&self.authorizer, header, ACTION_REPOSITORIES, interactive).await?;
        self.disk.edit(id, changes).map_err(failed)
    }

    async fn remove(&self, name: &str, interactive: bool, header: &Header<'_>) -> fdo::Result<()> {
        let family = self.family()?;
        let name = Name::parse(name).map_err(invalid)?;
        require(&self.authorizer, header, ACTION_REPOSITORIES, interactive).await?;
        self.disk.remove(family, &name).map_err(failed)
    }
}

/// What was asked to change, if it can be written.
fn changes(name: String, url: String, signed: &str) -> fdo::Result<Changes> {
    let given = |text: String| (!text.is_empty()).then_some(text);
    let changes = Changes {
        name: given(name),
        baseurl: given(url),
        signed_metadata: match signed {
            "" => None,
            "0" => Some(false),
            "1" => Some(true),
            _ => return Err(invalid("the signed index is 0, 1 or nothing")),
        },
    };
    if changes.is_empty() {
        return Err(invalid("nothing to change"));
    }
    changes.check().map_err(invalid)?;
    Ok(changes)
}

fn invalid(reason: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::InvalidArgs(reason.to_string())
}

fn failed(error: io::Error) -> fdo::Error {
    match error.kind() {
        io::ErrorKind::AlreadyExists => {
            fdo::Error::FileExists("there is already a repository or key of that name".into())
        }
        io::ErrorKind::NotFound => {
            fdo::Error::FileNotFound("there is no such repository that can be changed".into())
        }
        _ => fdo::Error::Failed(error.to_string()),
    }
}

/// What the caller gave, as something safe to put in the journal.
fn printable(text: &str) -> String {
    text.chars()
        .take(300)
        .map(|c| if c.is_ascii_graphic() { c } else { '?' })
        .collect()
}
