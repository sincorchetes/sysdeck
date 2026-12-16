//! The connection to `org.freedesktop.UDisks2` on the system bus.
//!
//! UDisks2 is a system service that asks polkit itself (`org.freedesktop.udisks2.manage-md-raid`
//! and the others of its modules). Every change is sent with `ALLOW_INTERACTIVE_AUTH`, because
//! it is only sent from a deliberate key press of the user, so the text agent of the TUI can
//! ask for the password. No service, capability or polkit action of ours is involved.

use std::{num::NonZeroUsize, time::Duration};

use futures_util::StreamExt;
use tokio::sync::{OnceCell, mpsc};
use zbus::{Connection, MatchRule, MessageStream, Proxy, message::Type};

use crate::props::{Objects, ROOT, clean};

pub const SERVICE: &str = "org.freedesktop.UDisks2";
const OBJ_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const QUEUED_SIGNALS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

/// Why something was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// UDisks2 is not running.
    NoService,
    /// The words of the system, or of the checks made before asking.
    Other(String),
}

impl Trouble {
    pub fn other(text: &str) -> Self {
        Self::Other(text.to_owned())
    }
}

/// Maps what the bus says to a [`Trouble`]: a missing service is told apart, and the words of
/// UDisks2 are cleaned.
pub fn trouble(error: zbus::Error) -> Trouble {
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
        zbus::Error::MethodError(_, Some(msg), _) if !msg.is_empty() => Trouble::Other(clean(&msg)),
        other => {
            let text = other.to_string();
            let words = text
                .split_once(": ")
                .map_or(text.as_str(), |(_, rest)| rest);
            // An error with no words of its own is still named.
            let words = if words.trim().is_empty() {
                text.as_str()
            } else {
                words
            };
            Trouble::Other(clean(words))
        }
    }
}

/// The connection, made when it is first needed.
#[derive(Default)]
pub struct Conn {
    connection: OnceCell<Connection>,
}

impl Conn {
    #[cfg(test)]
    pub fn over(connection: Connection) -> Self {
        let cell = OnceCell::new();
        let _ = cell.set(connection);
        Self { connection: cell }
    }

    pub async fn connect(&self) -> Result<&Connection, Trouble> {
        self.connection
            .get_or_try_init(Connection::system)
            .await
            .map_err(|e| Trouble::Other(clean(&e.to_string())))
    }

    pub async fn proxy<'a>(
        &'a self,
        path: &'a str,
        interface: &'static str,
    ) -> Result<Proxy<'a>, Trouble> {
        Proxy::new(self.connect().await?, SERVICE, path, interface)
            .await
            .map_err(trouble)
    }

    /// Everything UDisks2 describes.
    pub async fn objects(&self) -> Result<Objects, Trouble> {
        self.proxy(ROOT, OBJ_MANAGER)
            .await?
            .call("GetManagedObjects", &())
            .await
            .map_err(trouble)
    }

    /// Says on `events` whenever UDisks2 announces a change, for as long as it is open.
    pub async fn watch(&self, events: mpsc::Sender<()>) -> Result<(), Trouble> {
        let conn = self.connect().await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)
            .path_namespace(ROOT)
            .build()
            .map_err(trouble)?;
        let mut stream = MessageStream::for_match_rule(rule, conn, Some(QUEUED_SIGNALS))
            .await
            .map_err(trouble)?;
        while !events.is_closed() {
            match tokio::time::timeout(Duration::from_secs(3), stream.next()).await {
                Ok(Some(_)) => {
                    let _ = events.try_send(());
                }
                Ok(None) => return Err(Trouble::other("the bus closed the connection")),
                Err(_) => {}
            }
        }
        Ok(())
    }
}

/// Calls a method of an object that changes something, asking polkit interactively.
macro_rules! change {
    ($conn:expr, $path:expr, $iface:expr, $method:expr, $body:expr) => {
        $crate::udisks::change!($conn, $path, $iface, $method, $body, ())
    };
    ($conn:expr, $path:expr, $iface:expr, $method:expr, $body:expr, $ret:ty) => {
        $conn
            .proxy($path, $iface)
            .await?
            .call_with_flags::<_, _, $ret>(
                $method,
                zbus::proxy::MethodFlags::ALLOW_INTERACTIVE_AUTH,
                $body,
            )
            .await
            .map(|_| ())
            .map_err($crate::udisks::trouble)
    };
}
pub(crate) use change;

#[cfg(test)]
mod tests {
    use zbus::fdo;

    use super::*;

    #[test]
    fn a_service_that_is_not_there_is_told_apart() {
        for error in [
            fdo::Error::ServiceUnknown("x".into()),
            fdo::Error::NameHasNoOwner("x".into()),
        ] {
            assert_eq!(
                trouble(zbus::Error::FDO(Box::new(error))),
                Trouble::NoService
            );
        }
    }

    #[test]
    fn what_else_goes_wrong_is_said_in_its_own_words_and_cleaned() {
        let failed = zbus::Error::FDO(Box::new(fdo::Error::Failed("it\u{7} broke".into())));
        assert_eq!(trouble(failed), Trouble::Other("it  broke".into()));
        let text = trouble(zbus::Error::Failure("plain words".into()));
        assert_eq!(text, Trouble::Other("plain words".into()));
    }

    #[test]
    fn a_trouble_can_be_made_from_a_word() {
        assert_eq!(Trouble::other("x"), Trouble::Other("x".into()));
    }
}

#[cfg(test)]
mod method_errors {
    use zbus::{Message, names::OwnedErrorName};

    use super::*;

    fn method_error(name: &str, words: Option<&str>) -> zbus::Error {
        let message = Message::method_call("/", "Ping").build(&()).unwrap();
        let name = OwnedErrorName::try_from(name).unwrap();
        zbus::Error::MethodError(name, words.map(str::to_owned), message)
    }

    #[test]
    fn a_missing_service_is_told_apart_whatever_the_words() {
        for name in [
            "org.freedesktop.DBus.Error.ServiceUnknown",
            "org.freedesktop.DBus.Error.NameHasNoOwner",
        ] {
            assert_eq!(
                trouble(method_error(name, Some("no such name"))),
                Trouble::NoService
            );
        }
    }

    #[test]
    fn the_words_of_udisks_are_said_cleaned_and_a_missing_one_is_not_blank() {
        let denied = method_error(
            "org.freedesktop.UDisks2.Error.NotAuthorized",
            Some("not\u{7} allowed"),
        );
        assert_eq!(trouble(denied), Trouble::Other("not  allowed".into()));
        let silent = method_error("org.freedesktop.UDisks2.Error.Failed", Some(""));
        let Trouble::Other(text) = trouble(silent) else {
            panic!("it is a trouble");
        };
        assert!(
            !text.trim().is_empty(),
            "an empty message says nothing: {text:?}"
        );
        let none = method_error("org.freedesktop.UDisks2.Error.Failed", None);
        assert!(matches!(trouble(none), Trouble::Other(t) if !t.trim().is_empty()));
    }
}
