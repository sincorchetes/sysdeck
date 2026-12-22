//! The words of a notice, in the language of the user. **Numbers only**: the summary has no name, so
//! a notice says how many and not which, and the panel is where to look.

use rust_i18n::t;

use crate::notices::Notice;

/// The title and the body.
pub fn text(notice: &Notice) -> (String, String) {
    match *notice {
        Notice::Failing { sources: 0 } => (
            t!("notice.failing.title").into_owned(),
            t!("notice.failing.none").into_owned(),
        ),
        Notice::Failing { sources: 1 } => (
            t!("notice.failing.title").into_owned(),
            t!("notice.failing.one").into_owned(),
        ),
        Notice::Failing { sources } => (
            t!("notice.failing.title").into_owned(),
            t!("notice.failing.many", count = sources).into_owned(),
        ),
        Notice::Late { sources, hours } => {
            let which = if sources == 1 { "one" } else { "many" };
            let body = match hours {
                Some(hours) => t!(
                    format!("notice.late.{which}.old"),
                    count = sources,
                    hours = hours
                ),
                None => t!(format!("notice.late.{which}.never"), count = sources),
            };
            (t!("notice.late.title").into_owned(), body.into_owned())
        }
        Notice::Integrity => (
            t!("notice.integrity.title").into_owned(),
            t!("notice.integrity.body").into_owned(),
        ),
        Notice::Stale => (
            t!("notice.stale.title").into_owned(),
            t!("notice.stale.body").into_owned(),
        ),
        Notice::Finished => (
            t!("notice.finished.title").into_owned(),
            t!("notice.finished.body").into_owned(),
        ),
    }
}
