//! Where the cursor of each list is, and how the keys move it.

use sysdeck_ipp::Job as QueuedJob;

use super::{PrintingPanel, Section};

impl PrintingPanel {
    pub(super) fn len(&self) -> usize {
        match self.section {
            Section::Printers => self.printer_list().len(),
            Section::Jobs => self.job_list().len(),
            Section::Found => self.discovered().len(),
        }
    }

    pub(super) fn cursor(&mut self) -> &mut usize {
        match self.section {
            Section::Printers => &mut self.printer_cursor,
            Section::Jobs => &mut self.job_cursor,
            Section::Found => &mut self.found_cursor,
        }
    }

    pub(super) fn step(&mut self, delta: isize) {
        let last = self.len().saturating_sub(1);
        let cursor = self.cursor();
        *cursor = cursor.saturating_add_signed(delta).min(last);
    }

    pub(super) fn clamp_cursors(&mut self) {
        self.printer_cursor = self
            .printer_cursor
            .min(self.printer_list().len().saturating_sub(1));
        self.job_cursor = self.job_cursor.min(self.job_list().len().saturating_sub(1));
        self.found_cursor = self
            .found_cursor
            .min(self.discovered().len().saturating_sub(1));
    }

    pub(super) fn selected_job(&self) -> Option<&QueuedJob> {
        match self.section {
            Section::Jobs => self.job_list().get(self.job_cursor),
            Section::Printers | Section::Found => None,
        }
    }

    /// `Tab`: the queue (where the panel opens), the printers, what was found, and round again.
    pub(super) fn next_section(&self) -> Section {
        match self.section {
            Section::Jobs => Section::Printers,
            Section::Printers => Section::Found,
            Section::Found => Section::Jobs,
        }
    }
}
