//! What the user chose for the notices of the system backups (`sysdeck-backup-watch`): whether it
//! tells of a backup that fails or is late, and whether it tells of one that ends well. Kept in
//! `config.toml` (`[backup_notices]`), so it is untrusted. A notice of trouble is on unless the user
//! turned it off (a backup that fails and nobody hears of is the worst); one of success is off unless
//! chosen. See `docs/design/backups.md`, "State and alarms".

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupNotices {
    /// Whether it tells of a backup that fails or is late. Nothing chosen means yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trouble: Option<bool>,
    /// Whether it tells when a backup ends well. Nothing chosen means no.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
}

impl BackupNotices {
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }

    /// The same choices with what is not sensible dropped: a boolean has nothing to drop.
    pub fn sanitized(self) -> Self {
        self
    }

    pub fn trouble(&self) -> bool {
        self.trouble.unwrap_or(true)
    }

    pub fn success(&self) -> bool {
        self.success.unwrap_or(false)
    }

    /// The value the Settings panel sets when the row of the trouble is chosen again.
    pub fn next_trouble(&self) -> bool {
        !self.trouble()
    }

    /// The value the Settings panel sets when the row of the success is chosen again.
    pub fn next_success(&self) -> bool {
        !self.success()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouble_is_told_and_success_is_not_unless_chosen() {
        let nothing = BackupNotices::default();
        assert!(nothing.trouble() && !nothing.success());
        let chosen = BackupNotices {
            trouble: Some(false),
            success: Some(true),
        };
        assert!(!chosen.trouble() && chosen.success());
    }

    #[test]
    fn the_rows_flip_what_is_chosen() {
        let nothing = BackupNotices::default();
        assert!(!nothing.next_trouble() && nothing.next_success());
        let chosen = BackupNotices {
            trouble: Some(false),
            success: Some(true),
        };
        assert!(chosen.next_trouble() && !chosen.next_success());
    }

    #[test]
    fn sanitizing_keeps_what_was_chosen() {
        let chosen = BackupNotices {
            trouble: Some(false),
            success: Some(true),
        };
        assert_eq!(chosen.clone().sanitized(), chosen);
    }

    #[test]
    fn nothing_chosen_is_unset_and_a_choice_is_not() {
        assert!(BackupNotices::default().is_unset());
        for chosen in [
            BackupNotices {
                trouble: Some(true),
                success: None,
            },
            BackupNotices {
                trouble: None,
                success: Some(false),
            },
        ] {
            assert!(!chosen.is_unset());
        }
    }

    #[test]
    fn the_file_is_read_and_written_back_as_it_was() {
        let read: BackupNotices = toml::from_str("trouble = false\nsuccess = true\n").unwrap();
        assert_eq!((read.trouble, read.success), (Some(false), Some(true)));
        assert_eq!(
            toml::to_string(&read).unwrap(),
            "trouble = false\nsuccess = true\n"
        );
        assert_eq!(toml::to_string(&BackupNotices::default()).unwrap(), "");
    }
}
