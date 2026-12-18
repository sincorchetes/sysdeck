//! "CUPS is not installed" told apart from "CUPS is not running", from the backend to the screen.

use std::{fs, path::PathBuf, sync::Arc, time::Duration};

use ratatui::{Terminal, backend::TestBackend};
use rust_i18n::t;
use sysdeck_ipp::{Client, Error, JobId};
use sysdeck_panel::PanelView;

use crate::{
    backend::{Failure, Ipp, PrintBackend},
    fixtures::{Fake, printer},
    notice,
    panel::PrintingPanel,
    presence::Presence,
    work::{self, Reply},
};

/// A folder of the temporary directory that is removed when the test ends, also on a failure.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("sysdeck-absent-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn backend(socket_dir: &Folder, places: &[&Folder]) -> Ipp {
    let missing = socket_dir.0.join("cups.sock");
    let dirs = places.iter().map(|place| place.0.clone()).collect();
    Ipp::new(Client::at(&missing).with_timeout(Duration::from_millis(200)))
        .with_presence(Presence::new(missing, dirs))
}

#[test]
fn no_socket_and_no_cupsd_is_not_installed_for_every_call() {
    let nothing = Folder::new("nothing");
    let ipp = backend(&nothing, &[&nothing]);
    let id = JobId::new(1).unwrap();
    assert_eq!(ipp.printers().unwrap_err(), Failure::NotInstalled);
    assert_eq!(ipp.jobs().unwrap_err(), Failure::NotInstalled);
    assert_eq!(ipp.job(id).unwrap_err(), Failure::NotInstalled);
    assert_eq!(
        ipp.act(
            crate::backend::Action::Cancel,
            &crate::fixtures::job(1, sysdeck_ipp::JobState::Pending)
        )
        .unwrap_err(),
        Failure::NotInstalled
    );
    let name = sysdeck_ipp::PrinterName::new("hp").unwrap();
    assert_eq!(
        ipp.attributes(&name, &["printer-name"]).unwrap_err(),
        Failure::NotInstalled
    );
    assert_eq!(
        ipp.print(&name, b"x", "t").unwrap_err(),
        Failure::NotInstalled
    );
}

#[test]
fn no_socket_but_a_cupsd_on_the_disk_is_not_running() {
    let nothing = Folder::new("binary-socket");
    let places = Folder::new("binary-places");
    fs::write(places.0.join("cupsd"), b"").unwrap();
    let ipp = backend(&nothing, &[&places]);
    assert_eq!(ipp.printers().unwrap_err(), Failure::NotRunning);
    assert_eq!(ipp.jobs().unwrap_err(), Failure::NotRunning);
}

#[test]
fn without_a_presence_check_a_missing_socket_stays_not_running() {
    let ipp = Ipp::new(Client::at("/nonexistent/sysdeck/cups.sock"));
    assert_eq!(ipp.printers().unwrap_err(), Failure::NotRunning);
}

#[test]
fn only_a_missing_socket_can_be_not_installed() {
    let nothing = Folder::new("only-missing");
    let ipp = backend(&nothing, &[]);
    assert_eq!(ipp.failure(Error::Timeout), Failure::NotRunning);
    assert_eq!(ipp.failure(Error::UntrustedPeer), Failure::Other);
    assert_eq!(ipp.failure(Error::NotRunning), Failure::NotInstalled);
}

#[test]
fn both_not_there_failures_are_unreachable_and_nothing_else_is() {
    assert!(Failure::NotRunning.is_unreachable());
    assert!(Failure::NotInstalled.is_unreachable());
    for other in [Failure::NeedsAuthorization, Failure::Gone, Failure::Other] {
        assert!(!other.is_unreachable());
    }
}

fn screen(panel: &mut PrintingPanel) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(150, 8)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn panel_failing_with(failure: Failure) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(Err(failure))));
    panel.apply(Box::new(Reply::Jobs(Err(failure))));
    panel
}

#[test]
fn the_panel_says_which_of_the_two_it_is_and_shows_no_table() {
    let absent = screen(&mut panel_failing_with(Failure::NotInstalled));
    assert!(absent.contains("CUPS is not installed."), "{absent}");
    assert!(!absent.contains("not running"), "{absent}");
    let stopped = screen(&mut panel_failing_with(Failure::NotRunning));
    assert!(stopped.contains("CUPS is not running."), "{stopped}");
    assert!(!stopped.contains("not installed"), "{stopped}");
    assert!(!absent.contains("Your print queue"), "{absent}");
}

#[test]
fn not_there_comes_before_other_problems_whichever_of_the_two() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(Err(Failure::Other))));
    panel.apply(Box::new(Reply::Jobs(Err(Failure::NotInstalled))));
    assert_eq!(panel.problem(), Some(Failure::NotInstalled));
}

#[test]
fn the_notice_of_an_action_and_of_a_test_page_say_it_in_both_languages() {
    rust_i18n::set_locale("en-US");
    let name = sysdeck_ipp::PrinterName::new("hp").unwrap();
    let said = notice::printed(&name, Err(Failure::NotInstalled));
    assert_eq!(said.text, "CUPS is not installed");
    assert!(!said.good);
    assert_eq!(
        t!("not_installed", locale = "es-ES"),
        "CUPS no está instalado"
    );
    assert!(t!("view_not_installed", locale = "es-ES").contains("no está instalado"));
}

#[test]
fn a_test_page_stops_when_cups_is_not_installed() {
    let mut fake = Fake::with_jobs(vec![]);
    fake.extra = Err(Failure::NotInstalled);
    let request = work::Request::TestPage {
        printer: printer("hp"),
        is_default: false,
        when: 0,
    };
    let reply = work::run(&fake, request);
    assert!(matches!(
        reply,
        Reply::Printed(_, Err(Failure::NotInstalled))
    ));
    assert!(fake.prints.lock().unwrap().is_empty());
}
