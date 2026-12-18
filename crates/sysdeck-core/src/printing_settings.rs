//! What the user chose for printing: for now, whether the notices of `sysdeck-printingd` may carry
//! the name of a document. Kept in `config.toml` (`[printing]`), so it is untrusted. Off unless
//! chosen: a name can be a private thing, and a notice can be on a screen that is shared. See
//! `docs/design/printing.md`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintingSettings {
    /// Whether a notice says the name of the document. Nothing chosen means no.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_titles: Option<bool>,
}

impl PrintingSettings {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// The same choices with what is not sensible dropped: a boolean has nothing to drop.
    pub fn sanitized(self) -> Self {
        self
    }

    pub fn show_titles(&self) -> bool {
        self.show_titles.unwrap_or(false)
    }

    /// The value the Settings panel sets when the row is chosen again.
    pub fn next_show_titles(&self) -> bool {
        !self.show_titles()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_are_hidden_unless_chosen() {
        assert!(!PrintingSettings::default().show_titles());
        let chosen = PrintingSettings {
            show_titles: Some(true),
        };
        assert!(chosen.show_titles());
    }

    #[test]
    fn the_row_flips_what_is_shown() {
        assert!(PrintingSettings::default().next_show_titles());
        let shown = PrintingSettings {
            show_titles: Some(true),
        };
        assert!(!shown.next_show_titles());
    }

    #[test]
    fn nothing_chosen_is_unset_and_a_choice_is_not() {
        assert!(PrintingSettings::default().is_unset());
        assert!(
            !PrintingSettings {
                show_titles: Some(false)
            }
            .is_unset()
        );
    }

    #[test]
    fn the_file_is_read_and_written_back_as_it_was() {
        let read: PrintingSettings = toml::from_str("show_titles = true\n").unwrap();
        assert_eq!(read.show_titles, Some(true));
        assert_eq!(toml::to_string(&read).unwrap(), "show_titles = true\n");
        assert_eq!(toml::to_string(&PrintingSettings::default()).unwrap(), "");
    }
}
