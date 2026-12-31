//! The user's session service: what happens when the lid closes, nobody is there, the battery
//! runs low and the machine goes to sleep. It holds no privilege; logind and systemd decide what
//! it may do.

pub mod choices;
pub mod cli;
pub mod idle;
pub mod notify;
pub mod saver;
pub mod session;
pub mod watch;

rust_i18n::i18n!("locales", fallback = "en-US");
