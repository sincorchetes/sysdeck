//! PackageKit's phases and actions, in the user's words.

use rust_i18n::t;
use sysdeck_packagekit::{Info, Status};

pub(crate) fn status(status: Status) -> String {
    match status {
        Status::Waiting => t!("status_waiting"),
        Status::Querying => t!("status_querying"),
        Status::Refreshing => t!("status_refreshing"),
        Status::Downloading => t!("status_downloading"),
        Status::Installing => t!("status_installing"),
        Status::Removing => t!("status_removing"),
        Status::Updating => t!("status_updating"),
        Status::Checking => t!("status_checking"),
        Status::Committing => t!("status_committing"),
        Status::WaitingForAuthorization => t!("status_authorization"),
        Status::Finished => t!("status_finished"),
        Status::Other => t!("status_working"),
    }
    .into_owned()
}

/// What is being done to a package.
pub(crate) fn action(info: Info) -> String {
    match info {
        Info::Downloading => t!("action_downloading"),
        Info::Updating => t!("action_updating"),
        Info::Installing => t!("action_installing"),
        Info::Removing => t!("action_removing"),
        Info::Cleanup => t!("action_cleanup"),
        Info::Obsoleting => t!("action_obsoleting"),
        Info::Reinstalling => t!("action_reinstalling"),
        Info::Downgrading => t!("action_downgrading"),
        Info::Installed => t!("action_installed"),
        _ => t!("action_other"),
    }
    .into_owned()
}
