//! Telling the keyring that the prompter is there, **before** its memory is made private. The
//! keyring believes what this window answers to "may this program?" only if it could read which
//! program it is, and nobody can read that of a process whose memory is private. So the
//! connection that will hold the name of the prompter says it is there first, and the keyring
//! remembers what it found for that connection.

use std::time::Duration;

use sysdeck_core::keyring::PrompterDeskProxy;
use zbus::{Connection, fdo};

/// How long the keyring has to answer. It reads and hashes one file.
const WAIT: Duration = Duration::from_secs(5);

/// Whether there is a keyring to be the prompter of.
#[derive(Debug, PartialEq, Eq)]
pub enum Keyring {
    /// It runs. What it answered is not needed: one that does not serve programs outside
    /// sysdeck, one that says no and one that is slow all leave the prompter what it was, a
    /// window that asks for a password.
    There,
    /// Nobody holds its name. Only the keyring is answered (`serve`), so there is nothing to do;
    /// and a prompter that stayed, having told nobody which program it is, would be one that the
    /// keyring that starts later could not believe.
    NotRunning,
}

/// Says it and waits for the answer. The keyring is never started by this.
pub async fn say(connection: &Connection) -> Keyring {
    let said = async {
        let desk = PrompterDeskProxy::new(connection).await?;
        desk.here().await
    };
    match tokio::time::timeout(WAIT, said).await {
        Ok(Err(zbus::Error::FDO(error))) if is_no_owner(&error) => Keyring::NotRunning,
        _ => Keyring::There,
    }
}

fn is_no_owner(error: &fdo::Error) -> bool {
    matches!(
        error,
        fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_)
    )
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use sysdeck_core::keyring::{NAME, PATH};
    use sysdeck_testutil::PrivateBus;
    use zbus::{interface, message::Header};

    use super::*;

    /// The keyring, which writes down who said it was there.
    struct Desk(Arc<Mutex<Vec<String>>>);

    #[interface(name = "org.sysdeck.Keyring1.Prompter")]
    impl Desk {
        fn here(&self, #[zbus(header)] header: Header<'_>) {
            let sender = header.sender().unwrap().to_string();
            self.0.lock().unwrap().push(sender);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_keyring_hears_it_from_the_connection_that_says_it() {
        let bus = PrivateBus::start();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let keyring = bus.connect().await;
        keyring
            .object_server()
            .at(PATH, Desk(heard.clone()))
            .await
            .unwrap();
        keyring.request_name(NAME).await.unwrap();
        let prompter = bus.connect().await;

        assert_eq!(say(&prompter).await, Keyring::There);

        let own = prompter.unique_name().unwrap().to_string();
        assert_eq!(*heard.lock().unwrap(), [own]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn with_no_keyring_it_is_told_at_once_that_there_is_none() {
        let bus = PrivateBus::start();
        let prompter = bus.connect().await;
        let started = std::time::Instant::now();
        assert_eq!(say(&prompter).await, Keyring::NotRunning);
        assert!(started.elapsed() < WAIT);
    }

    /// A keyring that says no to whoever says it is there.
    struct Refusing;

    #[interface(name = "org.sysdeck.Keyring1.Prompter")]
    impl Refusing {
        fn here(&self) -> fdo::Result<()> {
            Err(fdo::Error::AccessDenied("not the prompter".into()))
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_keyring_that_says_no_is_still_a_keyring() {
        let bus = PrivateBus::start();
        let keyring = bus.connect().await;
        keyring.object_server().at(PATH, Refusing).await.unwrap();
        keyring.request_name(NAME).await.unwrap();
        let prompter = bus.connect().await;
        assert_eq!(say(&prompter).await, Keyring::There);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_keyring_that_has_no_desk_is_still_a_keyring() {
        let bus = PrivateBus::start();
        let keyring = bus.connect().await;
        keyring.request_name(NAME).await.unwrap();
        let prompter = bus.connect().await;
        assert_eq!(say(&prompter).await, Keyring::There);
    }
}
