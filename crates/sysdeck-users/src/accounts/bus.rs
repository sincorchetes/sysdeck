//! The real service: AccountsService (`org.freedesktop.Accounts`, system bus). It asks polkit
//! itself (`org.freedesktop.accounts.user-administration`), and the calls that change something
//! carry the flag that lets polkit prompt, only from the key press that asked.

use std::{collections::HashMap, os::unix::fs::MetadataExt};

use futures_util::{StreamExt, future::BoxFuture};
use tokio::sync::{OnceCell, mpsc};
use zbus::{
    Connection, MatchRule, MessageStream, OwnedObjectPath, OwnedVariant, Proxy,
    fdo::PropertiesProxy,
    message::Type,
    names::InterfaceName,
    proxy::{CacheProperties, MethodFlags},
};

use super::{Accounts, Action, Trouble};
use crate::{
    etc,
    model::{FIRST_PERSON, MAX_USERS, Snapshot, User, clean},
};

const SERVICE: &str = "org.freedesktop.Accounts";
const PATH: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
/// Signals kept while waiting, so a flood of them cannot fill memory.
const QUEUED_SIGNALS: std::num::NonZeroUsize = std::num::NonZeroUsize::new(64).unwrap();

type Properties = HashMap<String, OwnedVariant>;

/// AccountsService is asked for with a connection made the first time it is needed. `root` is
/// where `/etc` is read from.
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
            let properties = user_properties(connection, path.as_str())
                .await
                .map_err(trouble)?;
            users.extend(user(&properties));
        }
        users.sort_by_key(|u| u.uid);
        Ok(users)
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
            let accounts = Proxy::new(connection, SERVICE, PATH, SERVICE)
                .await
                .map_err(trouble)?;
            let ask = MethodFlags::ALLOW_INTERACTIVE_AUTH;
            match action {
                Action::Create {
                    name,
                    full_name,
                    admin,
                } => {
                    // 0 is a standard account and 1 an administrator.
                    let kind = i32::from(admin);
                    accounts
                        .call_with_flags::<_, _, OwnedObjectPath>(
                            "CreateUser",
                            ask,
                            &(name, full_name, kind),
                        )
                        .await
                        .map(|_| ())
                }
                Action::Delete { uid, remove_files } => accounts
                    .call_with_flags::<_, _, ()>("DeleteUser", ask, &(i64::from(uid), remove_files))
                    .await
                    .map(|_| ()),
            }
            .map_err(trouble)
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

async fn user_properties(connection: &Connection, path: &str) -> zbus::Result<Properties> {
    PropertiesProxy::builder(connection)
        .destination(SERVICE)
        .path(path.to_owned())
        .cache_properties(CacheProperties::No)
        .build()
        .await?
        .get_all(InterfaceName::from_static_str_unchecked(USER))
        .await
        .map_err(Into::into)
}

/// A person of what AccountsService said: not an account of the system, and with a name that is
/// text. Anything else it says is cleaned and bounded.
fn user(properties: &Properties) -> Option<User> {
    let text = |key: &str| {
        properties
            .get(key)
            .and_then(|v| <&str>::try_from(&**v).ok())
            .map(str::to_owned)
    };
    let uid = u32::try_from(u64::try_from(&**properties.get("Uid")?).ok()?).ok()?;
    let system = properties
        .get("SystemAccount")
        .and_then(|v| bool::try_from(&**v).ok())
        .unwrap_or(false);
    if system || uid < FIRST_PERSON {
        return None;
    }
    Some(User {
        uid,
        name: clean(&text("UserName")?),
        full_name: clean(&text("RealName").unwrap_or_default()),
        admin: properties
            .get("AccountType")
            .and_then(|v| i32::try_from(&**v).ok())
            == Some(1),
        locked: properties
            .get("Locked")
            .and_then(|v| bool::try_from(&**v).ok())
            .unwrap_or(false),
        home: clean(&text("HomeDirectory").unwrap_or_default()),
        shell: clean(&text("Shell").unwrap_or_default()),
        last_login: properties
            .get("LoginTime")
            .and_then(|v| i64::try_from(&**v).ok())
            .filter(|t| *t > 0),
        gid: None,
    })
}

/// The user running sysdeck, which the files of `/proc/self` belong to.
fn own_uid() -> u32 {
    std::fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
}

fn trouble(error: zbus::Error) -> Trouble {
    let missing = match &error {
        zbus::Error::FDO(e) => matches!(
            **e,
            zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
        ),
        zbus::Error::MethodError(name, _, _) => matches!(
            name.as_str(),
            "org.freedesktop.DBus.Error.ServiceUnknown"
                | "org.freedesktop.DBus.Error.NameHasNoOwner"
        ),
        _ => false,
    };
    if missing {
        return Trouble::NoService;
    }
    match error {
        zbus::Error::MethodError(_, Some(message), _) if !message.is_empty() => {
            Trouble::Other(clean(&message))
        }
        // The bus names the kind of error before the words of the service: only the words matter.
        other => {
            let text = other.to_string();
            let words = text
                .split_once(": ")
                .map_or(text.as_str(), |(_, rest)| rest);
            Trouble::Other(clean(words))
        }
    }
}

#[cfg(test)]
mod tests;
