//! The `org.sysdeck.Repositories1` D-Bus object.

use std::io;

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    repository::{
        Family, Key, Name, Repository, apt,
        edit::{Changes, MAX_CHANGES},
    },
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
        let call = (what.as_str(), interactive);
        let result = match checked {
            Ok((repository, key)) => self.add(&repository, &key, call, &header).await,
            Err(error) => Err(error),
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Changes keys of a repository that is already there (dnf). An empty value comments its
    /// line out. Only the lines of its section change, and never what decides trust.
    async fn edit_repository(
        &self,
        id: String,
        changes: Vec<(String, String)>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let changes = Changes(changes);
        let what = format!("edit repository {}: {}", printable(&id), said(&changes.0));
        let call = (what.as_str(), interactive);
        let result = match writable(&changes) {
            Ok(()) => self.edit(&id, &changes, call, &header).await,
            Err(error) => Err(error),
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Changes fields of one apt repository: `was` is its entry in `file`, named from
    /// `/etc/apt`, as the caller read it. Only the fields that decide no trust can change.
    async fn edit_apt_source(
        &self,
        file: String,
        was: String,
        changes: Vec<(String, String)>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!(
            "edit apt repository of {} ({}): {}",
            printable(&file),
            printable(&was),
            said(&changes)
        );
        let result = match apt_rewrite(&file, &was, Changes(changes)) {
            Ok(new) => {
                let call = (what.as_str(), interactive);
                self.apt(&file, &was, Some(&new), call, &header).await
            }
            Err(error) => Err(error),
        };
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }

    /// Takes one apt repository out of its file.
    async fn delete_apt_source(
        &self,
        file: String,
        was: String,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let what = format!(
            "delete apt repository of {} ({})",
            printable(&file),
            printable(&was)
        );
        let call = (what.as_str(), interactive);
        let result = self.apt(&file, &was, None, call, &header).await;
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
        let what = format!("remove repository {}", printable(&name));
        let call = (what.as_str(), interactive);
        let result = self.remove(&name, call, &header).await;
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

/// What a change is, as the journal says it, and whether the user may be asked to authenticate.
type Call<'a> = (&'a str, bool);

impl<A: Authorizer, J> RepositoryService<A, J> {
    fn family(&self) -> fdo::Result<Family> {
        self.disk.family().ok_or_else(|| {
            fdo::Error::NotSupported("sysdeck adds repositories only with dnf and apt".into())
        })
    }

    /// Asks polkit for a checked change and says which: its journal line, as far as it fits.
    async fn allow(&self, (what, interactive): Call<'_>, header: &Header<'_>) -> fdo::Result<()> {
        let about = Details::none().with("change", what);
        let action = ACTION_REPOSITORIES;
        require_for(&self.authorizer, header, action, &about, interactive).await
    }

    /// Nothing is touched unless polkit says yes.
    async fn add(
        &self,
        repository: &Repository,
        key: &Key,
        call: Call<'_>,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        self.allow(call, header).await?;
        self.disk.add(repository, key).map_err(failed)
    }

    async fn edit(
        &self,
        id: &str,
        changes: &Changes,
        call: Call<'_>,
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
        self.allow(call, header).await?;
        self.disk.edit(id, changes).map_err(failed)
    }

    async fn apt(
        &self,
        file: &str,
        was: &str,
        new: Option<&str>,
        call: Call<'_>,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        if self.family()? != Family::Apt {
            return Err(fdo::Error::NotSupported(
                "this machine does not use apt".into(),
            ));
        }
        // Found before anyone is asked for a password, and again when it is written.
        if !self.disk.has_apt(file, was) {
            return Err(failed(io::ErrorKind::NotFound.into()));
        }
        self.allow(call, header).await?;
        self.disk.change_apt(file, was, new).map_err(failed)
    }

    async fn remove(&self, name: &str, call: Call<'_>, header: &Header<'_>) -> fdo::Result<()> {
        let family = self.family()?;
        let name = Name::parse(name).map_err(invalid)?;
        self.allow(call, header).await?;
        self.disk.remove(family, &name).map_err(failed)
    }
}

/// Whether what was asked to change can be written.
fn writable(changes: &Changes) -> fdo::Result<()> {
    if changes.is_empty() {
        return Err(invalid("nothing to change"));
    }
    changes
        .check()
        .map_err(|refused| invalid(format!("{}: {}", printable(&refused.key), refused.why)))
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
        io::ErrorKind::PermissionDenied => fdo::Error::AccessDenied(
            "the repository files have lost the group of sysdeck: run \
             systemd-tmpfiles --create sysdeck.conf"
                .into(),
        ),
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

fn said(changes: &[(String, String)]) -> String {
    let each: Vec<String> = changes
        .iter()
        .take(MAX_CHANGES)
        .map(|(key, value)| format!("{}={}", printable(key), printable(value)))
        .collect();
    each.join(" ")
}

/// What the entry would be, if what was asked can be written.
fn apt_rewrite(file: &str, was: &str, changes: Changes) -> fdo::Result<String> {
    if changes.is_empty() {
        return Err(invalid("nothing to change"));
    }
    let deb822 = apt::format_of(file).ok_or_else(|| invalid("not a file of apt"))?;
    apt::rewrite(was, deb822, &changes)
        .map_err(|refused| invalid(format!("{}: {}", printable(&refused.key), refused.why)))
}
