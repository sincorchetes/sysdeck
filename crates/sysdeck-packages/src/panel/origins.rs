//! Showing only the packages of one repository. Every package says where it comes from in its
//! id, so this filters what the list already holds and asks PackageKit nothing.

use std::collections::BTreeMap;

use crossterm::event::KeyCode;
use sysdeck_packagekit::Package;
use sysdeck_panel::Scroll;

use super::PackagesPanel;

/// The repository a package comes from. What is installed also says how it got there
/// (`installed:`, `manual:`, `auto:`), which is not part of the repository.
pub(crate) fn origin(package: &Package) -> &str {
    let source = package.id.source();
    source.split_once(':').map_or(source, |(_, origin)| origin)
}

/// The box that offers the repositories of the list.
pub struct Picker {
    /// Each repository and how many packages of the list are its own.
    pub(crate) origins: Vec<(String, usize)>,
    /// The line under the cursor: 0 is all of them, then each repository.
    pub(crate) selected: usize,
    pub(crate) scroll: Scroll,
}

impl PackagesPanel {
    pub(super) fn open_picker(&mut self) {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for package in &self.packages {
            *counts.entry(origin(package)).or_default() += 1;
        }
        if counts.is_empty() {
            return;
        }
        let origins: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(name, count)| (name.to_owned(), count))
            .collect();
        let selected = origins
            .iter()
            .position(|(name, _)| Some(name) == self.origin.as_ref())
            .map_or(0, |at| at + 1);
        self.picker = Some(Picker {
            origins,
            selected,
            scroll: Scroll::default(),
        });
    }

    pub(super) fn step_picker(&mut self, delta: isize) {
        if let Some(picker) = &mut self.picker {
            let last = picker.origins.len();
            picker.selected = picker.selected.saturating_add_signed(delta).min(last);
        }
    }

    pub(super) fn type_in_picker(&mut self, code: KeyCode) {
        let Some(picker) = &self.picker else {
            return;
        };
        match code {
            KeyCode::Down | KeyCode::Char('j') => self.step_picker(1),
            KeyCode::Up | KeyCode::Char('k') => self.step_picker(-1),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let chosen = picker
                    .selected
                    .checked_sub(1)
                    .and_then(|at| picker.origins.get(at))
                    .map(|(name, _)| name.clone());
                self.picker = None;
                self.only_marked = false;
                self.selected = 0;
                self.filter_by(chosen);
            }
            KeyCode::Esc | KeyCode::Char('q' | 'o') => self.picker = None,
            _ => {}
        }
    }

    /// Keeps what the list shows in step with the repository chosen.
    pub(super) fn filter_by(&mut self, chosen: Option<String>) {
        self.shown = match &chosen {
            Some(name) => self
                .packages
                .iter()
                .filter(|p| origin(p) == name)
                .cloned()
                .collect(),
            None => vec![],
        };
        self.origin = chosen;
    }
}
