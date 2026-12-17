//! The rows of an option form: what each holds, and how a secret is kept.

use zeroize::Zeroizing;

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
    /// empty value means, shown while it is not being typed. What is typed is wiped, the whole
    /// of the memory it has and not only what is left of it after the backspaces, when the row
    /// goes: a password must not outlive its box.
    Text {
        value: Zeroizing<String>,
        allowed: fn(char) -> bool,
        max: usize,
        empty: String,
        /// Whether what is typed is secret: it is shown as stars.
        hidden: bool,
    },
}

pub struct OptionRow {
    pub(crate) label: String,
    pub(crate) setting: Setting,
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
            *value = Zeroizing::new(String::with_capacity(max));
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
                value: Zeroizing::new(value.into()),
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

    #[test]
    fn a_secret_has_room_for_all_it_may_hold_so_that_typing_never_moves_it() {
        let mut row = OptionRow::secret("passphrase", 64, "none");
        let Setting::Text { value, hidden, .. } = &mut row.setting else {
            panic!("a text row");
        };
        assert!(*hidden);
        let room = value.capacity();
        assert!(room >= 64);
        value.push_str(&"x".repeat(64));
        assert_eq!(
            value.capacity(),
            room,
            "it was moved: a copy is left behind"
        );
    }

    #[test]
    fn what_is_not_a_secret_is_not_hidden_and_keeps_what_it_was_given() {
        let row = OptionRow::text("name", "keep", |_| true, 16, "none");
        let Setting::Text { value, hidden, .. } = &row.setting else {
            panic!("a text row");
        };
        assert_eq!((value.as_str(), *hidden), ("keep", false));
        assert!(matches!(
            OptionRow::toggle("on", true).setting,
            Setting::Toggle(true)
        ));
        assert!(matches!(
            OptionRow::toggle("off", false).setting,
            Setting::Toggle(false)
        ));
    }
}
