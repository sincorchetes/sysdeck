//! Telling the user what the service did, or could not do, through the notification service of
//! the session (`org.freedesktop.Notifications`, whichever program shows them). Nothing is
//! drawn here, and having nobody to tell is not an error.

use std::collections::HashMap;

use rust_i18n::t;
use sysdeck_core::session_power::Action;
use zbus::{Connection, Variant};

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// How urgent, in the words of the specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Urgency {
    Normal = 1,
    Critical = 2,
}

/// What is said when the battery runs low and `action` is about to be done.
pub fn low_battery(percent: u8, action: Action) -> (String, String) {
    let body = match action {
        Action::Suspend => t!("low_battery_suspend"),
        Action::Hibernate => t!("low_battery_hibernate"),
        Action::PowerOff => t!("low_battery_power_off"),
        Action::Nothing => return (String::new(), String::new()),
    };
    (
        t!("low_battery", percent = percent).into_owned(),
        body.into_owned(),
    )
}

/// What is said when `action` could not be done, with the reason.
pub fn action_failed(action: Action, reason: &str) -> (String, String) {
    let word = match action {
        Action::Suspend => t!("action_suspend"),
        Action::Hibernate => t!("action_hibernate"),
        Action::PowerOff => t!("action_power_off"),
        Action::Nothing => return (String::new(), String::new()),
    };
    (
        t!("action_failed", action = word).into_owned(),
        clean(reason),
    )
}

pub fn lock_failed(reason: &str) -> (String, String) {
    (t!("lock_failed").into_owned(), clean(reason))
}

/// A reason comes from another program: it is cut and has no control characters.
fn clean(reason: &str) -> String {
    reason
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

/// Shows a notice. A session with nobody to show it only loses the notice.
pub async fn show(user: &Connection, notice: (String, String), urgency: Urgency) {
    let (summary, body) = notice;
    if summary.is_empty() {
        return;
    }
    let hints: HashMap<&str, Variant<'_>> =
        HashMap::from([("urgency", Variant::U8(urgency as u8))]);
    let sent = user
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "Notify",
            &(
                "sysdeck",
                0u32,
                "",
                summary,
                body,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        )
        .await;
    if let Err(error) = sent {
        eprintln!("sysdeck-sessiond: nobody to show a notice to: {error}");
    }
}

#[cfg(test)]
mod tests;
