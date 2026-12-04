//! A package that is a file on this machine: what it is, what installing it would do and
//! installing it. It is the only place where PackageKit may be let install what is not trusted,
//! and only when the caller says so for that one file.

use super::{ONLY_TRUSTED, PackageKit, SIMULATE};
use crate::{
    collected::Collected,
    error::Error,
    model::{Details, Exit, Package, PackageId},
    transaction::{Limits, Options, run},
};

const MAX_PATH: usize = 1024;
/// `PkErrorEnum`: no signature at all. A signature that is wrong is another error, and is never
/// passed over.
const MISSING_SIGNATURE: u32 = 31;
const UNSIGNED_REPOSITORY: u32 = 50;

/// Whether it was refused only because nothing signs it.
pub fn wants_untrusted(done: &Collected) -> bool {
    let code = done.error.as_ref().map(|(code, _)| *code);
    match code {
        Some(MISSING_SIGNATURE | UNSIGNED_REPOSITORY) => true,
        Some(_) => false,
        None => done.exit == Exit::NeedUntrusted,
    }
}

fn checked(path: &str) -> Result<Vec<&str>, Error> {
    let plain =
        path.starts_with('/') && path.len() <= MAX_PATH && !path.chars().any(char::is_control);
    plain
        .then(|| vec![path])
        .ok_or(Error::Invalid("a full path with no control characters"))
}

impl PackageKit {
    /// What the file says it is. It needs no password.
    pub async fn file_details(&self, path: &str) -> Result<(Option<PackageId>, Details), Error> {
        let done = self.read("GetDetailsLocal", &(checked(path)?,)).await?;
        done.details
            .into_iter()
            .next()
            .ok_or_else(|| Error::Failed("PackageKit said nothing of the file".to_owned()))
    }

    /// What installing the file would do, without doing it. It needs no password.
    pub async fn plan_file(&self, path: &str) -> Result<Vec<Package>, Error> {
        Ok(self
            .read("InstallFiles", &(SIMULATE, checked(path)?))
            .await?
            .packages)
    }

    /// Installs the file and what it depends on. With `trusted`, PackageKit refuses what nothing
    /// signs ([`wants_untrusted`] says so); without it, polkit asks for its own authorization.
    pub async fn install_file(
        &self,
        path: &str,
        trusted: bool,
        options: Options,
    ) -> Result<Collected, Error> {
        let flags = if trusted { ONLY_TRUSTED } else { 0 };
        run(
            &self.connection,
            "InstallFiles",
            &(flags, checked(path)?),
            options,
            Limits::CHANGE,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Restart;

    fn done(exit: Exit, code: Option<u32>) -> Collected {
        Collected {
            packages: vec![],
            details: vec![],
            updates: vec![],
            repos: vec![],
            restart: Restart::None,
            error: code.map(|c| (c, String::new())),
            exit,
        }
    }

    #[test]
    fn only_a_missing_signature_can_be_passed_over() {
        assert!(wants_untrusted(&done(Exit::Failed, Some(31))));
        assert!(wants_untrusted(&done(Exit::NeedUntrusted, None)));
        // A signature that is wrong, and any other failure, stays a failure.
        for code in [30, 5, 13] {
            assert!(
                !wants_untrusted(&done(Exit::NeedUntrusted, Some(code))),
                "{code}"
            );
        }
        assert!(!wants_untrusted(&done(Exit::Success, None)));
    }

    #[test]
    fn only_a_full_plain_path_is_sent() {
        assert!(checked("/tmp/a b.deb").is_ok());
        for bad in ["a.deb", "/tmp/a\n.deb", ""] {
            assert!(checked(bad).is_err(), "{bad:?}");
        }
    }
}

#[cfg(test)]
mod daemon_tests {
    use sysdeck_testutil::{PrivateBus, RealPackageKit};

    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn the_real_daemon_says_what_a_file_is() {
        let bus = PrivateBus::start();
        let Some(_daemon) = RealPackageKit::start(&bus).await else {
            return;
        };
        let client = PackageKit::new(bus.connect().await);
        let file = std::env::temp_dir().join(format!("sysdeck-local-{}.rpm", std::process::id()));
        std::fs::write(&file, "made up").unwrap();
        let path = file.to_str().unwrap();
        // The dummy backend answers with a package of its own, whatever the file holds.
        let (id, details) = client.file_details(path).await.unwrap();
        assert_eq!(id.unwrap().name(), "powertop");
        assert!(!details.summary.is_empty());
        assert!(client.plan_file(path).await.is_ok());
        std::fs::remove_file(&file).unwrap();
    }
}
