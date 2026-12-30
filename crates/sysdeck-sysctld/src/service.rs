//! The `org.sysdeck.Sysctl1` D-Bus object.

use std::{io, path::PathBuf};

use sysdeck_audit::{Journal, note_request};
use sysdeck_authz::{Authorizer, Details, require_for};
use sysdeck_core::{
    grant, own_file,
    sysctl::{MAX_ENTRIES, Settings, insert, is_name, render},
    wire::ACTION_SYSCTL,
};
use zbus::{Connection, fdo, interface, message::Header};

pub struct SysctlService<A, J> {
    path: PathBuf,
    authorizer: A,
    journal: J,
}

impl<A, J> SysctlService<A, J> {
    pub fn new(path: impl Into<PathBuf>, authorizer: A, journal: J) -> Self {
        Self {
            path: path.into(),
            authorizer,
            journal,
        }
    }
}

/// The settings, only if every one of them is allowed: nothing is written by halves.
fn checked(profile: &str, pairs: &[(String, String)]) -> fdo::Result<Settings> {
    if !is_name(profile) {
        return Err(fdo::Error::InvalidArgs(
            "that is not the name of a profile".into(),
        ));
    }
    if pairs.len() > MAX_ENTRIES {
        return Err(fdo::Error::LimitsExceeded("too many settings".into()));
    }
    let mut settings = Settings::new();
    for (at, (key, value)) in pairs.iter().enumerate() {
        if !insert(&mut settings, key, value) {
            let reason = format!(
                "setting {} is not one sysdeck changes",
                at.saturating_add(1)
            );
            return Err(fdo::Error::InvalidArgs(reason));
        }
    }
    Ok(settings)
}

#[interface(name = "org.sysdeck.Sysctl1")]
impl<A, J> SysctlService<A, J>
where
    A: Authorizer + Send + Sync + 'static,
    J: Journal + Send + Sync + 'static,
{
    /// Writes the settings of a profile for `systemd-sysctl` to apply; none empties the file.
    async fn write(
        &self,
        profile: String,
        settings: Vec<(String, String)>,
        interactive: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> fdo::Result<()> {
        let accepted = checked(&profile, &settings);
        // What is refused is not repeated in the journal: it is whatever the caller sent.
        let what = match &accepted {
            Ok(all) => {
                let list: Vec<_> = all.iter().map(|(k, v)| format!("{k}={v}")).collect();
                format!("write sysctl profile {profile}: {}", list.join(" "))
            }
            Err(_) => "write sysctl settings that are not allowed".to_owned(),
        };
        let result = self.decide(&profile, accepted, interactive, &header).await;
        note_request(&self.journal, connection, &header, &what, 0, &result).await;
        result
    }
}

impl<A: Authorizer, J: Journal> SysctlService<A, J> {
    async fn decide(
        &self,
        profile: &str,
        accepted: fdo::Result<Settings>,
        interactive: bool,
        header: &Header<'_>,
    ) -> fdo::Result<()> {
        let settings = accepted?;
        // What is written, and not only its name and how many: the name is the caller's to say.
        let list: Vec<_> = settings.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let about = Details::none()
            .with("profile", profile)
            .with("count", settings.len())
            .with("settings", list.join(" "));
        require_for(&self.authorizer, header, ACTION_SYSCTL, &about, interactive).await?;
        own_file::replace(&self.path, &render(profile, &settings)).map_err(|e| match e.kind() {
            // The file is made by the grant, and is the service's to write only with it.
            io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => grant::SYSCTL.refused(),
            _ => fdo::Error::Failed(e.to_string()),
        })
    }
}

#[cfg(test)]
mod limit_tests {
    use super::*;

    #[test]
    fn the_most_settings_are_taken_and_one_more_is_refused() {
        let one = ("vm.swappiness".to_owned(), "10".to_owned());
        assert!(checked("laptop", &vec![one.clone(); MAX_ENTRIES]).is_ok());
        assert!(matches!(
            checked("laptop", &vec![one; MAX_ENTRIES + 1]),
            Err(fdo::Error::LimitsExceeded(_))
        ));
    }
}
