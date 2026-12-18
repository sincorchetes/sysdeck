//! The test page: a one-page PDF made by this crate, with a data sheet of the printer, sent to
//! it with `Print-Job` (`docs/design/printing.md`, "The test page"). Nothing a user chose is
//! printed: the document is fixed, and what a device says about itself is sanitized and cut.

mod pdf;
mod sheet;
mod time;

pub use sheet::{ATTRIBUTES, Facts};

/// The name of the job in the queue.
pub const JOB_NAME: &str = "sysdeck test page";

/// The PDF for these facts.
pub fn pdf(facts: &Facts) -> Vec<u8> {
    pdf::render(&sheet::page(facts))
}

#[cfg(test)]
mod tests;
