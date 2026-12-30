//! What a service that writes files of the system answers when it was not given them, and how its
//! panel knows. On deb, rpm and Arch no service is given its files when the package is installed:
//! root gives them with `sysdeck-grant enable NAME` (`docs/design/security-audit.md`, M13). The
//! service does not look whether it was: it tries, and a write that is refused is the sign. Its
//! answer is an error with a name of its own, `<bus name>.Error.NotGranted`, which the panel reads
//! and does not parse, and turns into the sentence that names the command.

use std::sync::Arc;

use zbus::{
    DBusError, fdo,
    message::{Header, Message},
    names::{ErrorName, OwnedErrorName},
};

use crate::wire::{
    FANS_NAME, GPU_NAME, GROUPS_NAME, LOGIND_NAME, NETWORK_NAME, POWER_NAME, REPOSITORIES_NAME,
    SELINUX_NAME, SYSCTL_NAME,
};

/// The end of the name of the error, after the bus name of the service.
const NOT_GRANTED: &str = ".Error.NotGranted";

/// The grant of a service: the name of the service on the bus, and the name root types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grant {
    service: &'static str,
    name: &'static str,
}

pub const GROUPS: Grant = Grant::new(GROUPS_NAME, "groupd");
pub const REPOSITORIES: Grant = Grant::new(REPOSITORIES_NAME, "repod");
pub const NETWORK: Grant = Grant::new(NETWORK_NAME, "netd");
pub const SELINUX: Grant = Grant::new(SELINUX_NAME, "selinuxd");
pub const SYSCTL: Grant = Grant::new(SYSCTL_NAME, "sysctld");
pub const LOGIND: Grant = Grant::new(LOGIND_NAME, "logindd");
/// The three whose files udev gives (in `/sys`), only while the grant is on.
pub const POWER: Grant = Grant::new(POWER_NAME, "powerd");
pub const FANS: Grant = Grant::new(FANS_NAME, "fand");
pub const GPU: Grant = Grant::new(GPU_NAME, "gpud");

/// Every grant there is. `packaging/grants/` has one file for each, and `sysdeck-grant` the same
/// list of names.
pub const ALL: [Grant; 9] = [
    GROUPS,
    REPOSITORIES,
    NETWORK,
    SELINUX,
    SYSCTL,
    LOGIND,
    POWER,
    FANS,
    GPU,
];

impl Grant {
    const fn new(service: &'static str, name: &'static str) -> Self {
        Self { service, name }
    }

    /// The name root types: `groupd`.
    pub const fn name(self) -> &'static str {
        self.name
    }

    /// The name of the error of this service: `org.sysdeck.Groups1.Error.NotGranted`.
    pub fn error_name(self) -> String {
        format!("{}{NOT_GRANTED}", self.service)
    }

    /// What root runs to give the service its files.
    pub fn command(self) -> String {
        format!("sysdeck-grant enable {}", self.name)
    }

    /// What the service answers when a write of its own was refused.
    pub fn refused(self) -> fdo::Error {
        let text = format!(
            "the service has not been given the files it writes: as root, run `{}` (on NixOS, \
             turn on its option of the module)",
            self.command()
        );
        match OwnedErrorName::try_from(self.error_name()) {
            Ok(name) => fdo::Error::ZBus(zbus::Error::DBus(Arc::new(NotGranted { name, text }))),
            // A bus name of ours and a fixed end are always a name.
            Err(_) => fdo::Error::AccessDenied(text),
        }
    }

    /// Whether `error` is that answer, from this service.
    pub fn is_refusal(self, error: &zbus::Error) -> bool {
        match error {
            zbus::Error::MethodError(name, ..) => name.as_str() == self.error_name(),
            zbus::Error::DBus(inner) => inner.name().as_str() == self.error_name(),
            _ => false,
        }
    }
}

#[derive(Debug)]
struct NotGranted {
    name: OwnedErrorName,
    text: String,
}

impl DBusError for NotGranted {
    fn create_reply(&self, call: &Header<'_>) -> zbus::Result<Message> {
        Message::error(call, self.name()).build(&self.text)
    }

    fn name(&self) -> ErrorName<'_> {
        self.name.as_ref()
    }

    fn description(&self) -> Option<&str> {
        Some(&self.text)
    }
}

#[cfg(test)]
mod tests;
