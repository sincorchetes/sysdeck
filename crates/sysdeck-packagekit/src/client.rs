//! What a panel asks of PackageKit: the updates, the installed packages, a search, the detail of
//! a package, refreshing the lists, and installing, removing or updating (first as a simulation,
//! so the user sees what would change).
//!
//! Nothing here sends what it was not given by PackageKit itself: a package is named by an id that
//! was parsed (four plain parts), a search text is short and plain, and a list of ids is bounded.
//! Reading never asks for a password; a change is made with `interactive` only from a key press,
//! which lets PackageKit ask polkit, and only trusted packages are ever installed.

use zbus::{Connection, Proxy};

use crate::{
    collected::Collected,
    error::Error,
    model::{Daemon, Details, MAX_PART, Package, PackageId, UpdateDetail, clean},
    transaction::{Limits, Options, run},
};

/// `PkFilterEnum` is a set of bits, one for each filter, at the position of its number.
const FILTER_NONE: u64 = 1 << 1;
const FILTER_INSTALLED: u64 = 1 << 2;
/// `PkTransactionFlagEnum`: only trusted packages, and only simulate.
const ONLY_TRUSTED: u64 = 1 << 1;
const SIMULATE: u64 = 1 << 2;
const ALLOW_DOWNGRADE: u64 = 1 << 6;
/// Most packages in one request, most in one update (pacman updates the whole system at once,
/// and PackageKit takes a little over five thousand), and longest text searched.
const MOST_IDS: usize = 500;
const MOST_UPDATES: usize = 5_000;
const MAX_SEARCH: usize = 100;

/// What to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Install(Vec<PackageId>),
    /// Removing takes with it what depends on it, which the simulation shows first.
    Remove(Vec<PackageId>),
    Update(Vec<PackageId>),
    /// Install another version of what is installed, newer or older.
    Replace(Vec<PackageId>),
}

impl Change {
    pub fn ids(&self) -> &[PackageId] {
        match self {
            Self::Install(ids) | Self::Remove(ids) | Self::Update(ids) | Self::Replace(ids) => ids,
        }
    }
}

/// Where a search looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    Names,
    /// The name, the summary and the description.
    Details,
}

#[derive(Clone)]
pub struct PackageKit {
    connection: Connection,
}

fn ids_of(ids: &[PackageId], most: usize) -> Result<Vec<&str>, Error> {
    if ids.is_empty() || ids.len() > most {
        return Err(Error::Invalid("no package, or too many at once"));
    }
    Ok(ids.iter().map(PackageId::as_str).collect())
}

/// A read that did not succeed is an error with PackageKit's own words.
fn succeeded(collected: Collected) -> Result<Collected, Error> {
    use crate::model::Exit;
    match (collected.exit, &collected.error) {
        (Exit::Success, _) => Ok(collected),
        (_, Some((_, text))) => Err(Error::Failed(text.clone())),
        _ => Err(Error::Failed("PackageKit could not do it".to_owned())),
    }
}

impl PackageKit {
    pub fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// What the daemon is, which also says whether it is there.
    pub async fn daemon(&self) -> Result<Daemon, Error> {
        let proxy = Proxy::new(
            &self.connection,
            "org.freedesktop.PackageKit",
            "/org/freedesktop/PackageKit",
            "org.freedesktop.PackageKit",
        )
        .await?;
        let text = async |name: &str| {
            clean(
                &proxy.get_property::<String>(name).await.unwrap_or_default(),
                MAX_PART,
                false,
            )
        };
        let number = async |name: &str| proxy.get_property::<u32>(name).await.unwrap_or(0);
        let backend = proxy.get_property::<String>("BackendName").await?;
        Ok(Daemon {
            backend: clean(&backend, MAX_PART, false),
            distro: text("DistroId").await,
            version: format!(
                "{}.{}.{}",
                number("VersionMajor").await,
                number("VersionMinor").await,
                number("VersionMicro").await
            ),
            locked: proxy.get_property::<bool>("Locked").await.unwrap_or(false),
            network: number("NetworkState").await,
            roles: proxy.get_property::<u64>("Roles").await.unwrap_or(0),
        })
    }

    async fn read<B>(&self, method: &str, body: &B) -> Result<Collected, Error>
    where
        B: serde::Serialize + zbus::zvariant::DynamicType,
    {
        let done = run(
            &self.connection,
            method,
            body,
            Options::default(),
            Limits::READ,
        )
        .await?;
        succeeded(done)
    }

    /// The updates that are available, as PackageKit last knew them.
    pub async fn updates(&self) -> Result<Vec<Package>, Error> {
        Ok(self.read("GetUpdates", &(FILTER_NONE,)).await?.packages)
    }

    /// What each update is about: the text, the restart it asks for, the CVEs and bugs it fixes.
    pub async fn update_details(&self, ids: &[PackageId]) -> Result<Vec<UpdateDetail>, Error> {
        let ids = ids_of(ids, MOST_IDS)?;
        Ok(self.read("GetUpdateDetail", &(ids,)).await?.updates)
    }

    /// What is installed.
    pub async fn installed(&self) -> Result<Vec<Package>, Error> {
        Ok(self
            .read("GetPackages", &(FILTER_INSTALLED,))
            .await?
            .packages)
    }

    /// Packages that match a text, installed or not.
    pub async fn search(&self, text: &str, search: Search) -> Result<Vec<Package>, Error> {
        let text = text.trim();
        if text.is_empty()
            || text.chars().count() > MAX_SEARCH
            || text.chars().any(char::is_control)
        {
            return Err(Error::Invalid("a short text with no control characters"));
        }
        let method = match search {
            Search::Names => "SearchNames",
            Search::Details => "SearchDetails",
        };
        Ok(self
            .read(method, &(FILTER_NONE, vec![text]))
            .await?
            .packages)
    }

    /// Every version of a package that is installed or can be, as far as the backend says.
    pub async fn versions(&self, id: &PackageId) -> Result<Vec<Package>, Error> {
        let done = self
            .read("Resolve", &(FILTER_NONE, vec![id.name()]))
            .await?;
        Ok(done
            .packages
            .into_iter()
            .filter(|p| p.id.name() == id.name())
            .collect())
    }

    /// The summary, description, license and size of a package.
    pub async fn details(&self, id: &PackageId) -> Result<Details, Error> {
        let done = self.read("GetDetails", &(vec![id.as_str()],)).await?;
        Ok(done
            .details
            .into_iter()
            .next()
            .map(|(_, d)| d)
            .unwrap_or_default())
    }

    /// What the change would do, without doing it: the packages it would install, remove, update
    /// or make obsolete. It needs no password.
    pub async fn plan(&self, change: &Change) -> Result<Vec<Package>, Error> {
        Ok(self
            .change(change, SIMULATE | ONLY_TRUSTED, Options::default())
            .await?
            .packages)
    }

    /// Does the change. It is a key press that asks (`options.interactive`), so polkit may ask for
    /// the password. What PackageKit says, good or bad, is the answer: the caller reads `exit`.
    pub async fn apply(&self, change: &Change, options: Options) -> Result<Collected, Error> {
        self.change(change, ONLY_TRUSTED, options).await
    }

    async fn change(
        &self,
        change: &Change,
        flags: u64,
        options: Options,
    ) -> Result<Collected, Error> {
        let most = match change {
            Change::Update(_) => MOST_UPDATES,
            _ => MOST_IDS,
        };
        let ids = ids_of(change.ids(), most)?;
        let limits = if flags & SIMULATE == 0 {
            Limits::CHANGE
        } else {
            Limits::READ
        };
        match change {
            Change::Install(_) => {
                run(
                    &self.connection,
                    "InstallPackages",
                    &(flags, ids),
                    options,
                    limits,
                )
                .await
            }
            Change::Replace(_) => {
                let flags = flags | ALLOW_DOWNGRADE;
                run(
                    &self.connection,
                    "InstallPackages",
                    &(flags, ids),
                    options,
                    limits,
                )
                .await
            }
            Change::Update(_) => {
                run(
                    &self.connection,
                    "UpdatePackages",
                    &(flags, ids),
                    options,
                    limits,
                )
                .await
            }
            // With what depends on it, and without what it only needed: the user saw the list.
            Change::Remove(_) => {
                run(
                    &self.connection,
                    "RemovePackages",
                    &(flags, ids, true, false),
                    options,
                    limits,
                )
                .await
            }
        }
    }

    /// Asks the package manager to read its repositories again. It is a key press that asks.
    pub async fn refresh(&self, options: Options) -> Result<Collected, Error> {
        run(
            &self.connection,
            "RefreshCache",
            &(false,),
            options,
            Limits::CHANGE,
        )
        .await
    }
}

mod local;
mod offline;
mod repos;

pub use local::wants_untrusted;
pub use offline::{LastOffline, Offline};

#[cfg(test)]
mod tests;
