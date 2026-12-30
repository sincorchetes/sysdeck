//! The keyring of the session: the service that holds the key of the vault while it is
//! unlocked, on the session bus as `org.sysdeck.Keyring1`. See `docs/design/keyring.md`.
//!
//! It is the only program that ever has the key. Secrets come in and go out in pipes, never in
//! a message, and nothing here writes one to the journal.

pub mod access;
pub mod agent;
pub mod calm;
pub mod cli;
pub mod config;
pub mod door;
pub use sysdeck_core::keyring::pipe;
pub mod failure;
pub mod grants;
pub mod owners;
pub mod peer;
pub mod prompt;
pub mod secret_service;
pub mod service;
pub mod shared;
pub mod state;
pub mod triggers;

#[cfg(test)]
mod tests {
    #[test]
    fn the_pipe_takes_what_the_vault_takes_and_the_names_are_the_contract() {
        assert_eq!(
            sysdeck_core::keyring::pipe::MAX_SECRET,
            sysdeck_vault::limits::MAX_SECRET
        );
        assert_eq!(crate::service::NAME, "org.sysdeck.Keyring1");
        assert_eq!(crate::service::PATH, "/org/sysdeck/Keyring1");
    }
}
