//! `Draft` and `Applicable`: what the review screen shows and what a backend may be given.
//!
//! Only this module builds an `Applicable`, and only `Draft::try_apply` does. An `Applicable`
//! holds a `Profile<Never>`: its host devices are a `Vec<Never>`, empty by construction, so a
//! device cannot reach a writer through it (`hostdev`).

use crate::hostdev::{AppliedHostDevice, HostDevice};
use crate::path::{AllowList, HostPath};
use crate::schema::Profile;
use crate::size::ByteSize;

/// What the host says about itself, for the cross-checks and the allow-list.
#[derive(Debug, Clone)]
pub struct HostContext {
    pub cpus: u32,
    pub mem_total: ByteSize,
    pub home: HostPath,
    pub allowed: AllowList,
}

/// How much the user must be asked. Level R (refused) is an `Err`, not a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Applied with a visible warning in the review.
    Warn,
    /// A screen that names the consequence.
    Confirm,
    /// The user types the name of the machine.
    ConfirmPlus,
}

/// One thing the review screen must say. `code` is a key for the translated text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub level: Level,
    pub code: &'static str,
    /// The id of the disk, tag or card it is about, already validated.
    pub subject: Option<String>,
}

/// A profile that passed every check, host devices included. The review screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    profile: Profile<HostDevice>,
    findings: Vec<Finding>,
}

/// A profile with no host device: the only thing a backend and the XML writer accept.
///
/// The type system, checked here as compile-fail tests: nobody outside this module can build one
/// by hand, a `Never` has no values, and a host device does not fit in the applied type.
///
/// ```compile_fail,E0451
/// use sysdeck_machine_spec::Applicable;
/// let _ = Applicable { profile: todo!(), findings: Vec::new() };
/// ```
///
/// ```compile_fail,E0599
/// let _ = sysdeck_machine_spec::Never::Device;
/// ```
///
/// ```compile_fail,E0308
/// use sysdeck_machine_spec::{AppliedHostDevice, HostDevice};
/// fn smuggle(applied: &mut Vec<AppliedHostDevice>, device: HostDevice) {
///     applied.push(device);
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applicable {
    profile: Profile<AppliedHostDevice>,
    findings: Vec<Finding>,
}

/// What loading a profile gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Loaded {
    Applicable(Applicable),
    Draft(Draft),
}

impl Draft {
    pub(crate) const fn new(profile: Profile<HostDevice>, findings: Vec<Finding>) -> Self {
        Self { profile, findings }
    }

    pub const fn profile(&self) -> &Profile<HostDevice> {
        &self.profile
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// Becomes `Applicable` only with no host device; otherwise it comes back unchanged.
    pub fn try_apply(self) -> Result<Applicable, Box<Self>> {
        if !self.profile.host_devices.is_empty() {
            return Err(Box::new(self));
        }
        let p = self.profile;
        let profile = Profile {
            schema: p.schema,
            name: p.name,
            description: p.description,
            uuid: p.uuid,
            connection: p.connection,
            machine: p.machine,
            template: p.template,
            boot: p.boot,
            autostart: p.autostart,
            video: p.video,
            sound: p.sound,
            usb_redirect: p.usb_redirect,
            firmware: p.firmware,
            cpu: p.cpu,
            memory: p.memory,
            graphics: p.graphics,
            channels: p.channels,
            disks: p.disks,
            networks: p.networks,
            shared_folders: p.shared_folders,
            host_devices: Vec::new(),
        };
        Ok(Applicable {
            profile,
            findings: self.findings,
        })
    }
}

impl Applicable {
    pub const fn profile(&self) -> &Profile<AppliedHostDevice> {
        &self.profile
    }

    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }
}

impl Loaded {
    /// An `Applicable` when the draft can be one, otherwise the draft itself.
    pub fn of(draft: Draft) -> Self {
        match draft.try_apply() {
            Ok(applicable) => Self::Applicable(applicable),
            Err(draft) => Self::Draft(*draft),
        }
    }
}
