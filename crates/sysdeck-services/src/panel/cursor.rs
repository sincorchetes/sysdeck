//! Which services are listed and which one the cursor is on.

use sysdeck_core::units::ServiceEntry;

use super::ServicesPanel;

impl ServicesPanel {
    pub(crate) fn visible(&self) -> Vec<&ServiceEntry> {
        let needle = self.search.to_lowercase();
        self.snapshot.as_ref().map_or(vec![], |s| {
            s.services
                .iter()
                .filter(|x| self.scope.takes(x.user) && self.show.takes(x))
                .filter(|x| {
                    needle.is_empty()
                        || x.name.to_lowercase().contains(&needle)
                        || x.description.to_lowercase().contains(&needle)
                })
                .collect()
        })
    }

    pub(crate) fn cursor(&self) -> usize {
        let chosen = self.selected.as_ref();
        self.visible()
            .iter()
            .position(|s| Some(&(s.user, s.name.clone())) == chosen)
            .unwrap_or(0)
    }

    pub(crate) fn current(&self) -> Option<&ServiceEntry> {
        self.visible().get(self.cursor()).copied()
    }

    pub(super) fn step(&mut self, delta: isize) {
        let keys: Vec<(bool, String)> = self
            .visible()
            .iter()
            .map(|s| (s.user, s.name.clone()))
            .collect();
        if keys.is_empty() {
            return;
        }
        let to = self
            .cursor()
            .saturating_add_signed(delta)
            .min(keys.len() - 1);
        self.selected = Some(keys[to].clone());
    }
}
