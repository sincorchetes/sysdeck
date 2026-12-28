//! What the panel asks of the system. The panel only knows this trait, so the real service can
//! be replaced by a fake in the tests.

use futures_util::future::BoxFuture;
use tokio::sync::mpsc;

use crate::model::Snapshot;

mod bus;

pub use bus::Bus;

/// A change the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Create {
        name: String,
        full_name: String,
        admin: bool,
    },
    /// By number, so the name of the account cannot be mistaken for another. `name` and `home`
    /// are what the user was shown and confirmed: right before deleting, the account with that
    /// number must still have both, or nothing is deleted (the number may have been given to
    /// another account since).
    Delete {
        uid: u32,
        name: String,
        home: String,
        remove_files: bool,
    },
    CreateGroup {
        name: String,
    },
    DeleteGroup {
        name: String,
    },
    Members {
        group: String,
        add: Vec<String>,
        remove: Vec<String>,
    },
}

/// Why the service could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// AccountsService is not there to answer.
    NoService,
    /// `sysdeck-groupd` is not there to answer.
    NoGroupService,
    /// `sysdeck-groupd` answered that it was not given the group files.
    NotGranted,
    Other(String),
}

pub trait Accounts: Send + Sync + 'static {
    fn read(&self) -> BoxFuture<'_, Result<Snapshot, Trouble>>;

    /// Does `action`. It only comes from a key press, so polkit may ask for a password.
    fn act(&self, action: Action) -> BoxFuture<'_, Result<(), Trouble>>;

    /// Says (`()`) whenever the accounts change, until the connection is lost (an error) or the
    /// receiver is dropped (`Ok`).
    fn watch(&self, events: mpsc::Sender<()>) -> BoxFuture<'_, Result<(), Trouble>>;
}
