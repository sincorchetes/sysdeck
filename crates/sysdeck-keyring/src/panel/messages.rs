//! What the panel says of what happened, in the words of the user.

use rust_i18n::t;

use crate::job::{Done, Failure};

pub fn done(done: &Done) -> String {
    match done {
        Done::Created => t!("done_created"),
        Done::Unlocked => t!("done_unlocked"),
        Done::Locked => t!("done_locked"),
        Done::PasswordSet => t!("done_password"),
        Done::LoginSlotSet => t!("done_login_set"),
        Done::LoginSlotRemoved => t!("done_login_removed"),
        Done::Added(name) => t!("done_added", name = name),
        Done::Changed(name) => t!("done_changed", name = name),
        Done::Deleted(name) => t!("done_deleted", name = name),
        Done::Copied { name, .. } => t!("done_copied", name = name),
        Done::Refreshed => t!("done_refreshed"),
        Done::Prepared(_) => t!("done_prepared"),
        Done::Exported { count } => t!("done_exported", count = count),
        Done::Imported { added, replaced } => {
            t!("done_imported", added = added, replaced = replaced)
        }
    }
    .into_owned()
}

pub fn failure(failure: &Failure) -> String {
    match failure {
        Failure::NoService => t!("fail_no_service"),
        Failure::NoVault => t!("fail_no_vault"),
        Failure::Exists => t!("fail_exists"),
        Failure::Locked => t!("fail_locked"),
        Failure::Password => t!("fail_password"),
        Failure::Missing => t!("fail_missing"),
        Failure::LastSlot => t!("fail_last_slot"),
        Failure::Changed => t!("fail_changed"),
        Failure::Invalid => t!("fail_invalid"),
        Failure::NeedsPassword { .. } => t!("fail_protected"),
        Failure::Heavy { .. } => t!("fail_heavy"),
        Failure::Export(reason) => t!("fail_export", reason = reason),
        Failure::Import(reason) => t!("fail_import", reason = reason),
        Failure::Other(reason) => t!("fail_other", reason = reason),
    }
    .into_owned()
}
