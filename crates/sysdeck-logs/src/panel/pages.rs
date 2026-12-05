//! Putting in what the job read: pages and what was written since.

use super::{LogsPanel, MOST_KEPT, State};
use crate::model::{Entry, Page};

impl LogsPanel {
    /// Puts a page in: the first one replaces what is shown, an older one goes before it.
    pub(super) fn take_page(&mut self, page: Page, older: bool) {
        if older {
            self.loading_older = false;
            let added = page.entries.len();
            self.entries.splice(0..0, page.entries);
            self.selected += added;
            // Far back in the past the newest entries go, and following with them: what comes
            // next would leave a gap.
            if self.entries.len() > MOST_KEPT {
                self.entries.truncate(MOST_KEPT);
                self.selected = self.selected.min(MOST_KEPT - 1);
                self.set_follow(false);
            }
        } else {
            self.entries = page.entries;
            self.selected = self.entries.len().saturating_sub(1);
        }
        self.exhausted = page.exhausted;
        self.searched_to = page.searched_to;
        self.state = State::Ready;
    }

    pub(super) fn take_tail(&mut self, entries: Vec<Entry>) {
        let at_bottom = self.selected + 1 >= self.entries.len();
        self.entries.extend(entries);
        let extra = self.entries.len().saturating_sub(MOST_KEPT);
        if extra > 0 {
            self.entries.drain(0..extra);
            self.selected = self.selected.saturating_sub(extra);
        }
        if self.follow && at_bottom {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }
}
