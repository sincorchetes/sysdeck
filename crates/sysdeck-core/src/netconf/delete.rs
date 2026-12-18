//! Deleting a saved profile that the user confirmed, and nothing else.
//!
//! The object paths of NetworkManager are handed out again after it restarts, so the
//! path a panel kept can belong to another profile by the time the user says yes. The
//! panel keeps the uuid of what it showed, and the profile is read again right before
//! `Delete`: if it is gone, or its uuid is another one, nothing is deleted.

use zbus::{Connection, fdo};

use super::{
    client::{ClientError, bus, proxy},
    wire::Settings,
};

/// Why a profile was not deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeleteError {
    /// The profile at that path is gone or is another one: what the user confirmed is not
    /// what is there, so nothing was deleted.
    Changed,
    /// NetworkManager's own reason, or the name of its error.
    Bus(String),
}

/// The uuid a profile carries in its `connection` section, if it has a readable one.
pub fn uuid_of(settings: &Settings) -> Option<String> {
    let value = settings.get("connection")?.get("uuid")?;
    String::try_from(value.try_clone().ok()?).ok()
}

/// Deletes the profile at `profile` only if it still has the uuid `uuid`.
pub async fn delete(connection: &Connection, profile: &str, uuid: &str) -> Result<(), DeleteError> {
    let proxy = proxy(connection, profile).await.map_err(from_client)?;
    let live: Settings = match proxy.call("GetSettings", &()).await {
        Ok(settings) => settings,
        Err(error) if is_missing(&error) => return Err(DeleteError::Changed),
        Err(error) => return Err(from_client(bus(&error))),
    };
    if uuid_of(&live).as_deref() != Some(uuid) {
        return Err(DeleteError::Changed);
    }
    proxy
        .call::<_, _, ()>("Delete", &())
        .await
        .map_err(|error| from_client(bus(&error)))
}

fn from_client(error: ClientError) -> DeleteError {
    match error {
        ClientError::Bus(reason) => DeleteError::Bus(reason),
        ClientError::Edit(_) => DeleteError::Bus("the profile cannot be read".into()),
    }
}

/// Whether the error says that the profile is no longer there: the object, or its
/// interface, does not exist.
fn is_missing(error: &zbus::Error) -> bool {
    const GONE: [&str; 3] = [
        "org.freedesktop.DBus.Error.UnknownObject",
        "org.freedesktop.DBus.Error.UnknownMethod",
        "org.freedesktop.DBus.Error.UnknownInterface",
    ];
    match error {
        zbus::Error::MethodError(name, _, _) => GONE.contains(&name.as_str()),
        zbus::Error::FDO(error) => matches!(
            **error,
            fdo::Error::UnknownObject(_)
                | fdo::Error::UnknownMethod(_)
                | fdo::Error::UnknownInterface(_)
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::OwnedVariant;

    fn settings(uuid: Option<OwnedVariant>) -> Settings {
        let mut connection = std::collections::HashMap::new();
        connection.extend(uuid.map(|value| ("uuid".to_owned(), value)));
        Settings::from([("connection".to_owned(), connection)])
    }

    #[test]
    fn the_uuid_is_read_from_the_connection_section() {
        let value = OwnedVariant::try_from(zbus::Variant::from("abc".to_owned())).unwrap();
        assert_eq!(uuid_of(&settings(Some(value))).as_deref(), Some("abc"));
    }

    #[test]
    fn a_missing_or_mistyped_uuid_is_none() {
        assert_eq!(uuid_of(&settings(None)), None);
        let number = OwnedVariant::try_from(zbus::Variant::from(7u32)).unwrap();
        assert_eq!(uuid_of(&settings(Some(number))), None);
        assert_eq!(uuid_of(&Settings::new()), None);
    }

    #[test]
    fn only_the_errors_of_a_missing_object_count_as_gone() {
        let fdo = |error| zbus::Error::FDO(Box::new(error));
        assert!(is_missing(&fdo(fdo::Error::UnknownMethod("x".into()))));
        assert!(is_missing(&fdo(fdo::Error::UnknownObject("x".into()))));
        assert!(!is_missing(&fdo(fdo::Error::AccessDenied("x".into()))));
        assert!(!is_missing(&zbus::Error::Failure("x".into())));
    }
}
