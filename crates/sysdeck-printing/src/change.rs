//! What an administrator changes on a printer, and how the printer the user chose is pinned
//! (`docs/design/printing.md`, "Anti-TOCTOU"): the name alone is not enough, because the queue may
//! have been removed and made again under the same name, or its state may have moved on.

use sysdeck_ipp::{Printer, PrinterName};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The default of the system.
    Default,
    /// `true` resumes the printer, `false` pauses it.
    Enable(bool),
    /// Whether the queue takes new jobs.
    Accept(bool),
    Remove,
}

impl Change {
    /// Whether what the user confirmed depends on the state of the printer, so that a printer
    /// that has changed since is not the one that was confirmed.
    fn depends_on_state(self) -> bool {
        !matches!(self, Self::Default)
    }
}

/// The printer as the user saw it when they chose to change it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterPin {
    pub name: PrinterName,
    uuid: Option<String>,
    changed_at: Option<i32>,
    /// Jobs of everyone that were waiting when the user was asked (for a removal).
    pub queued: usize,
}

impl PrinterPin {
    pub fn of(printer: &Printer, queued: usize) -> Self {
        Self {
            name: printer.name.clone(),
            uuid: printer.uuid.as_ref().map(|uuid| uuid.as_str().to_owned()),
            changed_at: printer.state_change_time,
            queued,
        }
    }

    /// Whether `printer`, read just now, is the one that was pinned for this change.
    pub fn is(&self, printer: &Printer, change: Change) -> bool {
        printer.name == self.name
            && printer.uuid.as_ref().map(|uuid| uuid.as_str()) == self.uuid.as_deref()
            && (!change.depends_on_state() || printer.state_change_time == self.changed_at)
    }
}

#[cfg(test)]
mod tests;
