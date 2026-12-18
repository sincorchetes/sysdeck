//! The text of a notice, in the language of the user. The title of the document is part of it
//! only if the user asked (a title can be sensitive on a shared screen); the printer never is
//! left out.

use rust_i18n::t;

use crate::notices::Notice;

/// The reasons that have a translation; any other is shown as cupsd said it (sanitized).
const KNOWN: [&str; 16] = [
    "media-empty",
    "media-needed",
    "media-jam",
    "toner-empty",
    "marker-supply-empty",
    "offline",
    "shutdown",
    "connecting-to-device",
    "cover-open",
    "door-open",
    "input-tray-missing",
    "output-area-full",
    "job-canceled-at-device",
    "job-aborted-by-system",
    "printer-stopped",
    "document-format-error",
];

fn reason(keyword: &str) -> String {
    if KNOWN.contains(&keyword) {
        t!(format!("reason.{keyword}")).to_string()
    } else {
        keyword.to_owned()
    }
}

/// The summary and the body of a notice.
pub fn text(notice: &Notice, show_titles: bool) -> (String, String) {
    let titled = |printer: &str, title: &str| {
        if show_titles && !title.is_empty() {
            format!("{printer} · {title}")
        } else {
            printer.to_owned()
        }
    };
    match notice {
        Notice::Finished { printer, title } => {
            (t!("notice.finished").to_string(), titled(printer, title))
        }
        Notice::Failed {
            printer,
            title,
            reason: why,
        } => {
            let body = titled(printer, title);
            let body = if why.is_empty() {
                body
            } else {
                format!("{body} · {}", reason(why))
            };
            (t!("notice.failed").to_string(), body)
        }
        Notice::NeedsAttention {
            printer,
            reason: why,
        } => (
            t!("notice.attention").to_string(),
            format!("{printer} · {}", reason(why)),
        ),
    }
}

#[cfg(test)]
mod tests;
