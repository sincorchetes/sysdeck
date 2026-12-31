//! The contract of the printing service of the session (`sysdeck-printingd`,
//! `org.sysdeck.Printing1`): its names, its proxy, its door and the few bounded rows that the bar,
//! the jobs window and the panel read from it, so that none of them talks to CUPS to know what is
//! going on. **Every method is for the programs of sysdeck** (told by `sysdeck-owners`), and is
//! served only on the door, as the keyring's (`docs/design/keyring.md`, "The door"): on the
//! session bus there is the name, which starts the service, and the two signals, which carry
//! nothing. The service holds only metadata of the jobs **of the user** (no document, no
//! password), in memory, and it is gone at logout. Every text in a row was sanitized and cut where
//! it was read, and is cut again where it is shown. See `docs/design/printing.md`.

use std::path::Path;

use sysdeck_owners::door::Place;
pub use sysdeck_owners::door::place::runtime;
use zbus::Connection;

pub const NAME: &str = "org.sysdeck.Printing1";
pub const PATH: &str = "/org/sysdeck/Printing1";
/// Where the door of the service is, in the runtime folder of the user.
pub const PLACE: Place = Place {
    folder: "sysdeck-printing",
};

/// A connection to the service as an owner, through its door under `runtime`: the service is
/// started through `session` if it is not running, and its door is waited for. `private` is what
/// the owner does between the two looks of the door (`sysdeck_owners::door::knock`).
pub async fn connection(
    session: &Connection,
    runtime: &Path,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    PLACE.reach(session, NAME, runtime, private).await
}

/// [`connection`] under the runtime folder of this session.
pub async fn reach(
    session: &Connection,
    private: impl FnOnce() + Send + 'static,
) -> zbus::Result<Connection> {
    let runtime = runtime().ok_or_else(|| zbus::Error::Failure("no runtime folder".into()))?;
    connection(session, &runtime, private).await
}

/// The most printers and jobs the service keeps and a call gives.
pub const MOST_PRINTERS: usize = 50;
pub const MOST_JOBS: usize = 200;
/// The longest title and reason in a row, in columns.
pub const MOST_TITLE: usize = 80;
pub const MOST_REASON: usize = 120;
/// The longest text of a printer in a detail (its location, its model, its address), in columns.
pub const MOST_DETAIL: usize = 255;

/// A printer: name, state (`idle`, `processing` or `stopped`), whether it takes jobs, whether it
/// is the default of the system, and the reason it needs attention (empty if it does not).
pub type PrinterRow = (String, String, bool, bool, String);

/// What the panel needs of a printer that a row does not say: name, state (as in a row), whether
/// it takes jobs, whether it is the default, whether it is shared, the address of its device
/// (**without** any `user:password@`), its description, its location, its make and model, its
/// uuid (empty if it has none), and the seconds since the boot of cupsd at which its state last
/// changed (0 if unknown). The panel pins an administrator's change to the uuid and that time.
pub type PrinterDetail = (
    String,
    String,
    bool,
    bool,
    bool,
    String,
    String,
    String,
    String,
    String,
    i32,
);

/// A job of the user: id, uuid, printer, title, state (`pending`, `held`, `processing`,
/// `stopped`, `canceled`, `aborted` or `completed`), reason (empty if there is none), size in
/// KiB, and the seconds since the epoch at which it was created and at which it ended (0 if it
/// has not).
pub type JobRow = (u32, String, String, String, String, String, u32, u64, u64);

/// What the icon of the bar needs, and nothing that names a document: whether CUPS answers, how
/// many printers there are, how many jobs are queued, how many are printing, how many failed, and
/// whether a printer needs attention.
pub type Status = (bool, u32, u32, u32, u32, bool);

/// The four groups of the jobs window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Queued,
    Printing,
    Completed,
    Error,
}

impl Group {
    /// The group of a job by its state and its reason. A job that the user cancelled is not an
    /// error and is not told as one; one that the system cancelled or aborted is.
    pub fn of(state: &str, reason: &str) -> Self {
        match state {
            "pending" | "held" => Self::Queued,
            "processing" => Self::Printing,
            "completed" => Self::Completed,
            "canceled" if reason.contains("canceled-by-user") => Self::Completed,
            _ => Self::Error,
        }
    }
}

#[zbus::proxy(
    interface = "org.sysdeck.Printing1",
    default_service = "org.sysdeck.Printing1",
    default_path = "/org/sysdeck/Printing1"
)]
pub trait Printing {
    /// What the icon shows.
    fn status(&self) -> zbus::Result<Status>;
    /// The printers, the default first.
    fn list_printers(&self) -> zbus::Result<Vec<PrinterRow>>;
    /// The same printers with what the panel shows and pins of them, the default first.
    fn list_printer_details(&self) -> zbus::Result<Vec<PrinterDetail>>;
    /// The jobs of the user, the newest first.
    fn list_jobs(&self) -> zbus::Result<Vec<JobRow>>;
    /// Each action names the printer, the job id and the **uuid** that the user saw: the service
    /// reads the job again right before acting and does nothing if the id now has another uuid or
    /// its state no longer fits.
    fn cancel(&self, printer: &str, id: u32, uuid: &str) -> zbus::Result<()>;
    fn hold(&self, printer: &str, id: u32, uuid: &str) -> zbus::Result<()>;
    fn release(&self, printer: &str, id: u32, uuid: &str) -> zbus::Result<()>;
    /// Prints again a job that cupsd still holds; if the document is gone it says so.
    fn retry(&self, printer: &str, id: u32, uuid: &str) -> zbus::Result<()>;
    /// The user changed `[printing]` in `config.toml`: read it again.
    fn reload(&self) -> zbus::Result<()>;

    /// The jobs changed. It carries nothing: whoever listens asks `ListJobs`.
    #[zbus(signal)]
    fn jobs_changed(&self) -> zbus::Result<()>;
    /// The printers changed, or CUPS came or went. It carries nothing.
    #[zbus(signal)]
    fn printers_changed(&self) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_the_contract() {
        assert_eq!(NAME, "org.sysdeck.Printing1");
        assert_eq!(PATH, "/org/sysdeck/Printing1");
        assert_eq!(
            PLACE.path_in(Path::new("/run/user/1000")),
            Path::new("/run/user/1000/sysdeck-printing/door.sock")
        );
    }

    #[test]
    fn a_job_is_in_one_of_four_groups_by_its_state() {
        for (state, reason, group) in [
            ("pending", "", Group::Queued),
            ("held", "job-hold-until-specified", Group::Queued),
            ("processing", "", Group::Printing),
            ("completed", "job-completed-successfully", Group::Completed),
            ("aborted", "", Group::Error),
            ("stopped", "printer-stopped", Group::Error),
            ("canceled", "job-canceled-at-device", Group::Error),
            // What the user cancelled is not a failure.
            ("canceled", "job-canceled-by-user", Group::Completed),
            // What is not known is shown as a failure: it never hides one.
            ("something-new", "", Group::Error),
            ("", "", Group::Error),
        ] {
            assert_eq!(Group::of(state, reason), group, "{state} {reason}");
        }
    }

    #[test]
    fn the_bounds_are_what_the_design_says() {
        assert_eq!(MOST_PRINTERS, 50);
        assert_eq!(MOST_JOBS, 200);
        assert_eq!(MOST_TITLE, 80);
        assert_eq!(MOST_REASON, 120);
        assert_eq!(MOST_DETAIL, 255);
    }
}
