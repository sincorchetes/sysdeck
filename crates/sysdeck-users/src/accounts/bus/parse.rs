//! Parsing and error mapping for D-Bus replies from AccountsService and `sysdeck-groupd`.

use std::{collections::HashMap, os::unix::fs::MetadataExt};

use zbus::{
    Connection, OwnedVariant, fdo::PropertiesProxy, names::InterfaceName, proxy::CacheProperties,
};

use super::super::Trouble;
use crate::model::{FIRST_PERSON, User, clean};

const USER: &str = "org.freedesktop.Accounts.User";

pub(super) type Properties = HashMap<String, OwnedVariant>;

pub(super) async fn user_properties(
    connection: &Connection,
    service: &'static str,
    path: &str,
) -> zbus::Result<Properties> {
    PropertiesProxy::builder(connection)
        .destination(service)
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
pub(super) fn user(properties: &Properties) -> Option<User> {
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
pub(super) fn own_uid() -> u32 {
    std::fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
}

pub(super) fn trouble(error: zbus::Error) -> Trouble {
    map_trouble(error, Trouble::NoService)
}

pub(super) fn group_trouble(error: zbus::Error) -> Trouble {
    if sysdeck_core::grant::GROUPS.is_refusal(&error) {
        return Trouble::NotGranted;
    }
    map_trouble(error, Trouble::NoGroupService)
}

fn map_trouble(error: zbus::Error, missing_trouble: Trouble) -> Trouble {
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
        return missing_trouble;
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
