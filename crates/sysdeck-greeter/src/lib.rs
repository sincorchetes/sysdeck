//! The login screen of sysdeck, without its screen: what it says to greetd, the sessions it
//! offers and the steps of a login. greetd does the privileged part (PAM, the session in logind,
//! starting the session); this crate is the unprivileged side that asks it to.

pub mod ipc;
pub mod login;
pub mod sessions;
