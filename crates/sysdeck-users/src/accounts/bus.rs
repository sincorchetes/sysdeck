//! The real services: AccountsService (`org.freedesktop.Accounts`) for users and `sysdeck-groupd`
//! (`org.sysdeck.Groups1`) for groups, both on the system bus. Calls that change something carry
//! the flag that lets polkit prompt, only from the key press that asked.

use futures_util::{StreamExt, future::BoxFuture};
use sysdeck_authz::{Authorizer, PolkitAuthorizer};
use sysdeck_core::daemon;
use tokio::sync::{OnceCell, mpsc};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, Proxy, message::Type, proxy::MethodFlags,
};

use super::{Accounts, Action, Trouble};
use crate::{
    etc,
    model::{MAX_USERS, Snapshot, User},
};

mod parse;
use parse::{group_trouble, own_uid, trouble, user, user_properties};

const SERVICE: &str = "org.freedesktop.Accounts";
const PATH: &str = "/org/freedesktop/Accounts";
/// The action of polkit under which AccountsService changes the accounts of others.
const ADMINISTRATION: &str = "org.freedesktop.accounts.user-administration";
/// Signals kept while waiting, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: std::num::NonZeroUsize = std::num::NonZeroUsize::new(64).unwrap();

/// AccountsService and `sysdeck-groupd` share a connection made the first time it is needed.
/// `root` is where `/etc` is read from.
pub struct Bus {
    connection: OnceCell<Connection>,
    root: std::path::PathBuf,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            connection: OnceCell::new(),
            root: "/".into(),
        }
    }
}

impl Bus {
    /// A client over `connection`, reading `/etc` from `root`: for the tests.
    #[cfg(test)]
    pub fn over(connection: Connection, root: std::path::PathBuf) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self {
            connection: cell,
            root,
        }
    }

    async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(e.to_string()))
    }

    async fn users(&self) -> Result<Vec<User>, Trouble> {
        let connection = self.connect().await?;
        let accounts = Proxy::new(connection, SERVICE, PATH, SERVICE)
            .await
            .map_err(trouble)?;
        let paths: Vec<OwnedObjectPath> = accounts
            .call("ListCachedUsers", &())
            .await
            .map_err(trouble)?;
        let mut users = Vec::new();
        for path in paths.iter().take(MAX_USERS) {
            let properties = user_properties(connection, SERVICE, path.as_str())
                .await
                .map_err(trouble)?;
            users.extend(user(&properties));
        }
        users.sort_by_key(|u| u.uid);
        Ok(users)
    }

    async fn create_user(
        &self,
        connection: &Connection,
        name: String,
        full_name: String,
        admin: bool,
    ) -> Result<(), Trouble> {
        let accounts = Proxy::new(connection, SERVICE, PATH, SERVICE)
            .await
            .map_err(trouble)?;
        // 0 is a standard account and 1 an administrator.
        let kind = i32::from(admin);
        accounts
            .call_with_flags::<_, _, OwnedObjectPath>(
                "CreateUser",
                MethodFlags::ALLOW_INTERACTIVE_AUTH,
                &(name, full_name, kind),
            )
            .await
            .map(|_| ())
            .map_err(trouble)
    }

    /// Reads the accounts again and checks that `uid` is still the account the user confirmed.
    async fn confirm_still_there(&self, uid: u32, name: &str, home: &str) -> Result<(), Trouble> {
        let found = self.users().await?.into_iter().find(|u| u.uid == uid);
        match found {
            Some(user) if user.name == name && user.home == home => Ok(()),
            _ => Err(Trouble::Other(
                "the account is not the one that was confirmed any more: nothing was deleted"
                    .into(),
            )),
        }
    }

    /// Asks polkit, with the password if it wants one, whether this program may change other
    /// accounts, before the account is read again: so that the reading is right before the
    /// deletion and not before a dialog that may stay open as long as the person likes (finding
    /// A-58 of the audit of 2026-12-29). AccountsService keeps the answer for a while
    /// (`auth_admin_keep`), so its own question then needs no password.
    async fn authorize(&self, connection: &Connection) -> Result<(), Trouble> {
        let me = connection
            .unique_name()
            .map(ToString::to_string)
            .unwrap_or_default();
        PolkitAuthorizer::new(connection.clone())
            .check(&me, ADMINISTRATION, true)
            .await
            .map_err(|error| Trouble::Other(error.to_string()))
    }

    /// Without a password asked for: polkit was asked just before, and if it did not keep its
    /// answer the deletion fails instead of asking while the account could change.
    async fn delete_user(
        &self,
        connection: &Connection,
        uid: u32,
        remove_files: bool,
    ) -> Result<(), Trouble> {
        let accounts = Proxy::new(connection, SERVICE, PATH, SERVICE)
            .await
            .map_err(trouble)?;
        accounts
            .call::<_, _, ()>("DeleteUser", &(i64::from(uid), remove_files))
            .await
            .map_err(trouble)
    }
}

impl Accounts for Bus {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>> {
        Box::pin(async move {
            let mut users = self.users().await?;
            let root = self.root.clone();
            let (groups, mains) =
                tokio::task::spawn_blocking(move || (etc::groups(&root), etc::main_groups(&root)))
                    .await
                    .map_err(|e| Trouble::Other(e.to_string()))?;
            for user in &mut users {
                user.gid = mains.iter().find(|(n, _)| *n == user.name).map(|(_, g)| *g);
            }
            Ok(Snapshot {
                users,
                groups,
                me: own_uid(),
            })
        })
    }

    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let connection = self.connect().await?;
            match action {
                Action::Create {
                    name,
                    full_name,
                    admin,
                } => self.create_user(connection, name, full_name, admin).await,
                Action::Delete {
                    uid,
                    name,
                    home,
                    remove_files,
                } => {
                    self.authorize(connection).await?;
                    self.confirm_still_there(uid, &name, &home).await?;
                    self.delete_user(connection, uid, remove_files).await
                }
                Action::CreateGroup { name } => daemon::create_group(connection, &name, true)
                    .await
                    .map_err(group_trouble),
                Action::DeleteGroup { name } => daemon::delete_group(connection, &name, true)
                    .await
                    .map_err(group_trouble),
                Action::Members { group, add, remove } => {
                    for user in &add {
                        daemon::add_member(connection, &group, user, true)
                            .await
                            .map_err(group_trouble)?;
                    }
                    for user in &remove {
                        daemon::remove_member(connection, &group, user, true)
                            .await
                            .map_err(group_trouble)?;
                    }
                    Ok(())
                }
            }
        })
    }

    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>> {
        Box::pin(async move {
            let connection = self.connect().await?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender(SERVICE)
                .path_namespace(PATH)
                .build()
                .map_err(trouble)?;
            let mut signals = MessageStream::for_match_rule(rule, connection, Some(QUEUED_SIGNALS))
                .await
                .map_err(trouble)?;
            while !events.is_closed() {
                let waited =
                    tokio::time::timeout(std::time::Duration::from_secs(3), signals.next()).await;
                match waited {
                    Ok(Some(_)) => {
                        let _ = events.try_send(());
                    }
                    Ok(None) => return Err(Trouble::Other("the bus closed the connection".into())),
                    Err(_) => {}
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod group_tests;
#[cfg(test)]
mod pin_tests;
#[cfg(test)]
mod tests;
