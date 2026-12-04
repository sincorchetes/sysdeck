//! The client of `sysdeck-repod`.

use zbus::Connection;

use crate::repository::edit::Changes;

// The literals must match `wire::{REPOSITORIES_NAME, REPOSITORIES_PATH}`.
#[zbus::proxy(
    interface = "org.sysdeck.Repositories1",
    default_service = "org.sysdeck.Repositories1",
    default_path = "/org/sysdeck/Repositories1"
)]
trait Repositories {
    #[allow(clippy::too_many_arguments)]
    fn add_repository(
        &self,
        name: &str,
        url: &str,
        suite: &str,
        components: &[String],
        signed_metadata: bool,
        key: &[u8],
        interactive: bool,
    ) -> zbus::Result<()>;
    fn edit_repository(
        &self,
        id: &str,
        changes: &[(String, String)],
        interactive: bool,
    ) -> zbus::Result<()>;
    fn edit_apt_source(
        &self,
        file: &str,
        was: &str,
        changes: &[(String, String)],
        interactive: bool,
    ) -> zbus::Result<()>;
    fn delete_apt_source(&self, file: &str, was: &str, interactive: bool) -> zbus::Result<()>;
    fn remove_repository(&self, name: &str, interactive: bool) -> zbus::Result<()>;
}

/// A repository to add, as the user gave it. The service checks all of it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepository {
    pub name: String,
    pub url: String,
    /// apt's, and empty with dnf.
    pub suite: String,
    pub components: Vec<String>,
    pub signed_metadata: bool,
    /// The signing key, armored or binary.
    pub key: Vec<u8>,
}

/// Asks for a repository to be added. `interactive` lets the service ask for the password.
pub async fn add_repository(
    conn: &Connection,
    new: &NewRepository,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .add_repository(
            &new.name,
            &new.url,
            &new.suite,
            &new.components,
            new.signed_metadata,
            &new.key,
            interactive,
        )
        .await
}

/// Asks for the repository `id` that is already there to be changed.
pub async fn edit_repository(
    conn: &Connection,
    id: &str,
    changes: &Changes,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .edit_repository(id, &changes.0, interactive)
        .await
}

/// Asks for a repository that sysdeck added to be removed, with its key.
pub async fn remove_repository(
    conn: &Connection,
    name: &str,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .remove_repository(name, interactive)
        .await
}

/// Asks for the apt repository whose entry in `file` is `was` to be changed.
pub async fn edit_apt_source(
    conn: &Connection,
    file: &str,
    was: &str,
    changes: &Changes,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .edit_apt_source(file, was, &changes.0, interactive)
        .await
}

/// Asks for that repository to be taken out of its file.
pub async fn delete_apt_source(
    conn: &Connection,
    file: &str,
    was: &str,
    interactive: bool,
) -> zbus::Result<()> {
    RepositoriesProxy::new(conn)
        .await?
        .delete_apt_source(file, was, interactive)
        .await
}
