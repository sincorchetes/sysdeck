//! The rows of an option form: what each holds, and how a secret is kept.

use zeroize::Zeroize;

/// What a row holds.
pub enum Setting {
    Toggle(bool),
    /// One of `options`, by index.
    Choice {
        options: Vec<String>,
        at: usize,
    },
    /// Shown and never changed.
    Fixed(String),
    /// Text of which only some characters are taken, up to `max` bytes. `empty` is what an
    /// empty value means, shown while it is not being typed.
    Text {
        value: String,
        allowed: fn(char) -> bool,
        max: usize,
        empty: String,
        /// Whether what is typed is secret: it is shown as stars.
        hidden: bool,
    },
}

impl Setting {
    /// Wipes what is typed in a secret, the whole of the memory it has and not only what is
    /// left of it after the backspaces. Other settings hold nothing to hide.
    fn wipe(&mut self) {
        if let Self::Text {
            value,
            hidden: true,
            ..
        } = self
        {
            value.zeroize();
        }
    }
}

pub struct OptionRow {
    pub(crate) label: String,
    pub(crate) setting: Setting,
}

/// A secret does not outlive its box: it is wiped when the row goes.
impl Drop for OptionRow {
    fn drop(&mut self) {
        self.setting.wipe();
    }
}

impl OptionRow {
    pub fn toggle(label: impl Into<String>, on: bool) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Toggle(on),
        }
    }

    pub fn choice(label: impl Into<String>, options: Vec<String>, at: usize) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Choice { options, at },
        }
    }
    /// A value that is only there to be read.
    pub fn fixed(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Fixed(value.into()),
        }
    }

    /// A secret (a password, a PIN): anything printable up to `max` bytes, shown as stars.
    /// `empty` is what leaving it empty means ("unchanged", for example).
    pub fn secret(label: impl Into<String>, max: usize, empty: impl Into<String>) -> Self {
        let mut row = Self::text(label, "", |c| !c.is_control(), max, empty);
        if let Setting::Text { hidden, value, .. } = &mut row.setting {
            *hidden = true;
            // All the room it will ever need, so that typing never moves it and leaves a copy
            // of what was typed in the memory it came from.
            *value = String::with_capacity(max);
        }
        row
    }

    pub fn text(
        label: impl Into<String>,
        value: impl Into<String>,
        allowed: fn(char) -> bool,
        max: usize,
        empty: impl Into<String>,
    ) -> Self {
        Self {
            label: label.into(),
            setting: Setting::Text {
                value: value.into(),
                allowed,
                max,
                empty: empty.into(),
                hidden: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(row: &OptionRow) -> &str {
        match &row.setting {
            Setting::Text { value, .. } => value,
            _ => panic!("a text row"),
        }
    }

    #[test]
    fn a_secret_has_room_for_all_it_may_hold_and_is_wiped() {
        let mut row = OptionRow::secret("passphrase", 64, "none");
        let Setting::Text { value, .. } = &mut row.setting else {
            panic!("a text row");
        };
        assert!(value.capacity() >= 64, "typing must never move it");
        value.push_str("hunter2hunter2");
        row.setting.wipe();
        assert_eq!(text_of(&row), "");
    }

    #[test]
    fn what_is_not_a_secret_is_left_alone() {
        let mut row = OptionRow::text("name", "keep", |_| true, 16, "none");
        row.setting.wipe();
        assert_eq!(text_of(&row), "keep");
        let mut toggle = OptionRow::toggle("on", true);
        toggle.setting.wipe();
        assert!(matches!(toggle.setting, Setting::Toggle(true)));
    }
}
