//! The sources that are loaded: one for each indicator that is on, and none for one that is
//! off, so an indicator turned off costs nothing (no thread, no connection).

use sysdeck_core::bar_indicators::{BarIndicators, Indicator};

use crate::{source::Source, state::State};

/// Makes the source of an indicator, or `None` when it has none yet.
pub type Make = Box<dyn FnMut(Indicator) -> Option<Box<dyn Source>> + Send>;

pub struct Bank {
    make: Make,
    loaded: Vec<(Indicator, Box<dyn Source>)>,
}

impl Bank {
    pub fn new(make: Make) -> Self {
        Self {
            make,
            loaded: Vec::new(),
        }
    }

    /// Loads what is on and was not loaded, and drops what is off, as the choices say. The
    /// sources are kept in the order the icons are drawn.
    pub fn follow(&mut self, choice: &BarIndicators) {
        self.loaded
            .retain(|(indicator, _)| choice.is_on(*indicator));
        for indicator in Indicator::ALL {
            let loaded = self.loaded.iter().any(|(i, _)| *i == indicator);
            if choice.is_on(indicator)
                && !loaded
                && let Some(source) = (self.make)(indicator)
            {
                self.loaded.push((indicator, source));
            }
        }
        self.loaded
            .sort_by_key(|(indicator, _)| Indicator::ALL.iter().position(|i| i == indicator));
    }

    /// What each loaded indicator shows now, in drawing order; one with nothing to show is
    /// left out.
    pub fn read(&mut self) -> Vec<State> {
        self.loaded
            .iter_mut()
            .filter_map(|(_, source)| source.read())
            .collect()
    }

    pub fn loaded(&self) -> Vec<Indicator> {
        self.loaded
            .iter()
            .map(|(indicator, _)| *indicator)
            .collect()
    }
}

#[cfg(test)]
mod tests;
