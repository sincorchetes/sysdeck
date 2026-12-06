//! The unit under the cursor, as the lines of a NixOS configuration, when the panel made it.
//! sysdeck writes none of it; the user reads it and copies it where their configuration is.
//!
//! Only the user's own units that this panel wrote (their file reads back exactly as the panel
//! would write it, see [`sysdeck_core::unit_file::parse`]) have an equivalent that is certain:
//! the units of the system come from the packages and modules of the machine, and which option
//! turns one on is not something systemd can say.

use sysdeck_core::{
    nix::Config,
    unit_file::{self, NewUnit, add_to_nix},
};

use super::ServicesPanel;

impl ServicesPanel {
    pub(super) fn nixos_of_selection(&self) -> Option<String> {
        if !self.declarative {
            return None;
        }
        let entry = self.current().filter(|e| e.user)?;
        let dir = self.dir.as_ref()?;
        let stem = entry.name.strip_suffix(".service")?;
        let service = dir
            .read(&entry.name)
            .and_then(|text| unit_file::parse(&entry.name, &text))?;
        let mut config = Config::default();
        config.comment("A unit made in the Services panel, as NixOS would have it.");
        add_to_nix(&mut config, &service);
        // The timer that starts it, if the panel made one too.
        let timer_file = format!("{stem}.timer");
        let timer = dir
            .read(&timer_file)
            .and_then(|text| unit_file::parse(&timer_file, &text));
        if let Some(timer @ NewUnit::Timer(spec)) = &timer
            && spec.service() == entry.name
        {
            add_to_nix(&mut config, timer);
        }
        Some(config.render())
    }
}

#[cfg(test)]
mod tests;
