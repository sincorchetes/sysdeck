//! The color the user wants of each monitor: what the `color` file says (`sysdeck-color`) and the
//! curves of the ICC profiles it names, read again when the file changes. Nothing here touches
//! a screen: it says which table a monitor has at a minute of the day.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sysdeck_color::{Curve, MAX_PROFILE_BYTES, Ramp, Wish, parse, vcgt};

/// The longest `color` file that is read; sysdeck writes less than a kilobyte.
const MAX_FILE_BYTES: usize = 64 * 1024;

#[derive(Default)]
pub struct Tints {
    wish: Wish,
    /// The curve of each profile that was read, by the monitor it is for.
    curves: HashMap<String, Curve>,
}

/// What is in a regular file of at most `most` bytes; a longer one is an error, not cut.
fn read_bounded(path: &Path, most: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("it is not a file"));
    }
    let mut bytes = Vec::new();
    let limit = u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1);
    file.take(limit).read_to_end(&mut bytes)?;
    if bytes.len() > most {
        return Err(io::Error::other("it is too big"));
    }
    Ok(bytes)
}

fn curve_of(path: &str) -> Result<Option<Curve>, String> {
    let bytes = read_bounded(Path::new(path), MAX_PROFILE_BYTES).map_err(|e| e.to_string())?;
    vcgt(&bytes).map_err(|error| format!("{error:?}"))
}

impl Tints {
    /// Reads the file again, and the profiles it names. A file that is not there wants nothing.
    /// True if what is wanted is not what it was.
    pub fn read_again(&mut self, file: &Path) -> bool {
        let wish = match read_bounded(file, MAX_FILE_BYTES) {
            Ok(bytes) => parse(&String::from_utf8_lossy(&bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Wish::default(),
            Err(error) => {
                eprintln!("sysdeck-wm: {}: {error}", file.display());
                Wish::default()
            }
        };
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
