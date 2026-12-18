//! The printing service of the session: what is going on in CUPS for the user (the printers and
//! **their own jobs**), in memory only, told to the programs of sysdeck where the user acts and
//! to nobody else. CUPS is asked over IPP (`sysdeck-ipp`); what its notifier says is only a reason
//! to ask again. See `docs/design/printing.md`.

#![forbid(unsafe_code)]

pub mod act;
pub mod cups;
pub mod failure;
pub mod follow;
pub mod notices;
pub mod notifier;
pub mod owners;
pub mod rows;
pub mod say;
pub mod service;
pub mod settings;
pub mod state;
pub mod subscribe;
pub mod words;

rust_i18n::i18n!("locales", fallback = "en-US");

#[cfg(test)]
mod testing;
