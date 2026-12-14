//! The color the user wants of each monitor: what the `color` file says (`sysdeck-color`) and the
//! curves of the ICC profiles it names, read again when the file changes. Nothing here touches
//! a screen: it says which table a monitor has at a minute of the day.

use std::collections::HashMap;
use std::path::Path;

use sysdeck_color::{Curve, MAX_PROFILE_BYTES, Ramp, Wish, read, read_bounded, vcgt};

#[derive(Default)]
pub struct Tints {
    wish: Wish,
    /// The curve of each profile that was read, by the monitor it is for.
    curves: HashMap<String, Curve>,
}

fn curve_of(path: &str) -> Result<Option<Curve>, String> {
    let bytes = read_bounded(Path::new(path), MAX_PROFILE_BYTES).map_err(|e| e.to_string())?;
    vcgt(&bytes).map_err(|error| format!("{error:?}"))
}

impl Tints {
    /// Reads the file again, and the profiles it names. A file that is not there wants nothing.
    /// True if what is wanted is not what it was.
    pub fn read_again(&mut self, file: &Path) -> bool {
        let wish = read(file).unwrap_or_else(|error| {
            eprintln!("sysdeck-wm: {}: {error}", file.display());
            Wish::default()
        });
        let mut curves = HashMap::new();
        for profile in &wish.profiles {
            match curve_of(&profile.path) {
                Ok(Some(curve)) => {
                    curves.insert(profile.monitor.clone(), curve);
                }
                Ok(None) => eprintln!("sysdeck-wm: {} has no curve for the screen", profile.path),
                Err(error) => eprintln!("sysdeck-wm: {}: {error}", profile.path),
            }
        }
        let changed = wish != self.wish || curves != self.curves;
        (self.wish, self.curves) = (wish, curves);
        changed
    }

    /// The table of `size` entries for `monitor` at `minute` of the day; none if the card has no
    /// table of that size.
    pub fn ramp(&self, monitor: &str, size: usize, minute: u16) -> Option<Ramp> {
        let multipliers = self.wish.night.at(minute).multipliers();
        Ramp::new(size, self.curves.get(monitor), multipliers)
    }
}

#[cfg(test)]
mod tests;
