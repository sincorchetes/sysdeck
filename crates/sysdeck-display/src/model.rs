//! What the panel shows, in its own terms. Everything read from `/sys` is untrusted and is
//! cleaned and bounded on the way in (see `read`).

/// The two places the kernel keeps a brightness that a person sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subsystem {
    /// The backlight of a screen (`/sys/class/backlight`).
    Backlight,
    /// A light of the keyboard (`/sys/class/leds/*kbd_backlight`).
    Leds,
}

impl Subsystem {
    /// The word `systemd-logind` takes for it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Backlight => "backlight",
            Self::Leds => "leds",
        }
    }
}

/// A light whose brightness can be set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub subsystem: Subsystem,
    /// The name the kernel gives it: `intel_backlight`, `asus::kbd_backlight`.
    pub name: String,
    /// For a backlight, how the kernel drives it: `raw`, `platform` or `firmware`.
    pub kind: String,
    pub value: u32,
    pub max: u32,
}

impl Device {
    /// Where it is now, as a whole percent.
    pub fn percent(&self) -> u32 {
        if self.max == 0 {
            return 0;
        }
        let percent = (u64::from(self.value) * 100 + u64::from(self.max) / 2) / u64::from(self.max);
        u32::try_from(percent.min(100)).unwrap_or(100)
    }

    /// The lowest a person may set: a screen is never turned off from here (it could not be seen
    /// to be turned back on), a light of the keyboard may be.
    pub fn minimum(&self) -> u32 {
        match self.subsystem {
            Subsystem::Backlight => 1.max(self.max / 100).min(self.max),
            Subsystem::Leds => 0,
        }
    }

    /// A value inside what the light takes.
    pub fn clamp(&self, value: u32) -> u32 {
        value.clamp(self.minimum(), self.max)
    }

    /// The value for a whole percent of the way up.
    pub fn at_percent(&self, percent: u32) -> u32 {
        let value = (u64::from(self.max) * u64::from(percent.min(100)) + 50) / 100;
        self.clamp(u32::try_from(value).unwrap_or(self.max))
    }

    /// One step up (`+1`) or down (`-1`): five percent, or one level when the light has few.
    pub fn stepped(&self, direction: i32) -> u32 {
        const FEW_LEVELS: u32 = 20;
        const STEP: u32 = 5;
        if self.max <= FEW_LEVELS {
            let moved = i64::from(self.value) + i64::from(direction);
            return self.clamp(u32::try_from(moved.max(0)).unwrap_or(0));
        }
        let moved = i64::from(self.percent()) + i64::from(direction) * i64::from(STEP);
        self.at_percent(u32::try_from(moved.clamp(0, 100)).unwrap_or(0))
    }
}

/// A text from `/sys`: control characters replaced, and bounded.
pub fn clean(text: &str) -> String {
    text.chars()
        .take(64)
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests;
