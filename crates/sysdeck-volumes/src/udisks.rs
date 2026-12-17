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

use crate::props::{MANAGER, MAX_ERROR, Objects, ROOT, clean, clean_to};

pub const SERVICE: &str = "org.freedesktop.UDisks2";
const OBJ_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const IF_MANAGER: &str = "org.freedesktop.UDisks2.Manager";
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
    // The words are what follows the name of the error, which is what a service that answers
    // `name: words` says; and an error with no words of its own is still named.
    let text = error.to_string();
    let words = text
        .split_once(": ")
        .map_or(text.as_str(), |(_, rest)| rest);
    let words = if words.trim().is_empty() {
        text.as_str()
    } else {
        words
    };
    Trouble::Other(clean_to(words, MAX_ERROR))
}

/// The system bus, with the modules of UDisks2 (LVM2, Btrfs) asked for. UDisks2 loads them on
/// demand, when a client asks with `EnableModules`: found on a real system, where without it
/// `Manager.BTRFS` and the LVM2 interfaces were not there. An older UDisks2 that does not know the
/// call, or one that loads them at startup, answers an error that is not a reason to stop.
async fn system_with_modules() -> zbus::Result<Connection> {
    let connection = Connection::system().await?;
    enable_modules(&connection).await;
    Ok(connection)
}

async fn enable_modules(connection: &Connection) {
    if let Ok(manager) = Proxy::new(connection, SERVICE, MANAGER, IF_MANAGER).await {
        let _ = manager.call::<_, _, ()>("EnableModules", &(true,)).await;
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
            .get_or_try_init(system_with_modules)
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

#[cfg(test)]
mod modules_tests {
    use std::sync::{Arc, Mutex};

    use sysdeck_testutil::PrivateBus;
    use zbus::interface;

    use super::*;

    struct Manager(Arc<Mutex<Vec<bool>>>);

    #[interface(name = "org.freedesktop.UDisks2.Manager")]
    impl Manager {
        fn enable_modules(&self, enable: bool) {
            self.0.lock().unwrap().push(enable);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_modules_are_asked_for_and_a_udisks2_that_does_not_know_the_call_is_no_trouble() {
        let bus = PrivateBus::start();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let service = bus
            .builder()
            .name(SERVICE)
            .serve_at(MANAGER, Manager(asked.clone()))
            .build()
            .await
            .unwrap();
        enable_modules(&bus.connect().await).await;
        assert_eq!(*asked.lock().unwrap(), [true]);
        drop(service);
        let empty = PrivateBus::start();
        enable_modules(&empty.connect().await).await;
    }
}

#[cfg(test)]
mod error_bound_tests {
    use super::*;

    #[test]
    fn what_udisks2_says_went_wrong_is_kept_far_longer_than_a_property() {
        let long = "w".repeat(MAX_ERROR + 100);
        let Trouble::Other(text) = trouble(zbus::Error::Failure(format!("it: {long}"))) else {
            panic!("a trouble with words");
        };
        assert_eq!(text.chars().count(), MAX_ERROR);
        const { assert!(MAX_ERROR > crate::props::MAX_TEXT * 2) };
    }

    #[test]
    fn the_words_have_no_control_characters_and_are_cut_where_they_are_told() {
        assert_eq!(clean_to("a\nb\u{7}c", 10), "a b c");
        assert_eq!(clean_to("abcdef", 3), "abc");
        assert_eq!(crate::props::clean("abcdef"), "abcdef");
    }
}

#[cfg(test)]
mod method_error_tests {
    use super::*;

    fn method_error(words: Option<&str>) -> zbus::Error {
        let message = zbus::Message::method_call("/org/example", "Method")
            .build(&())
            .expect("a message");
        let name = zbus::names::OwnedErrorName::try_from("org.example.Error.Failed").unwrap();
        zbus::Error::MethodError(name, words.map(str::to_owned), message)
    }

    #[test]
    fn the_words_of_the_service_are_what_is_said_and_an_error_with_none_is_still_named() {
        assert_eq!(
            trouble(method_error(Some("Device is busy"))),
            Trouble::other("Device is busy")
        );
        let Trouble::Other(named) = trouble(method_error(Some(""))) else {
            panic!("a trouble with words");
        };
        assert!(named.contains("org.example.Error.Failed"), "{named}");
        let Trouble::Other(none) = trouble(method_error(None)) else {
            panic!("a trouble with words");
        };
        assert!(
            !none.trim().is_empty(),
            "an error with no words is still named"
        );
    }
}
