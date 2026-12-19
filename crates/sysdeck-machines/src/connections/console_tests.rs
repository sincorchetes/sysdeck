//! `o`: the serial console of the chosen machine, in a tab of the Terminal.

use super::*;
use crate::work::{Request, run};
use std::io::{Cursor, Read, Write};
use std::sync::Mutex;
use sysdeck_libvirt::{
    Capabilities, Console, DomainInfo, DomainStats, DomainUuid, DomainXml, FakeHypervisor, HvError,
    Verified, World, XmlKind,
};
use tokio::sync::mpsc;

/// A hypervisor that has the console: what the machines say comes from the in-memory fake, and
/// the console prints a banner and keeps what is typed.
struct WithConsole {
    inner: FakeHypervisor,
    refuse: bool,
    typed: Arc<Mutex<Vec<u8>>>,
}

struct Keep(Arc<Mutex<Vec<u8>>>);

impl Write for Keep {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Hypervisor for WithConsole {
    fn connection(&self) -> Connection {
        self.inner.connection()
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            console: true,
            ..self.inner.capabilities()
        }
    }

    fn list_domains(&self) -> Result<Vec<DomainInfo>, HvError> {
        self.inner.list_domains()
    }

    fn domain(&self, uuid: DomainUuid) -> Result<DomainInfo, HvError> {
        self.inner.domain(uuid)
    }

    fn domain_xml(&self, uuid: DomainUuid, kind: XmlKind) -> Result<DomainXml, HvError> {
        self.inner.domain_xml(uuid, kind)
    }

    fn domain_stats(&self) -> Result<Vec<DomainStats>, HvError> {
        self.inner.domain_stats()
    }

    fn apply(&self, verified: &Verified) -> Result<(), HvError> {
        self.inner.apply(verified)
    }

    fn open_console(&self, _uuid: DomainUuid) -> Result<Console, HvError> {
        if self.refuse {
            return Err(HvError::Denied);
        }
        Ok(Console {
            input: Box::new(Keep(self.typed.clone())),
            output: Box::new(Cursor::new(b"SeaBIOS\r\n".to_vec())),
        })
    }
}

/// The system connection with a console, over a world where machine 0 runs and machine 1 does not.
fn system(refuse: bool) -> (Machines, Arc<Mutex<Vec<u8>>>) {
    let mut world = World::sample(2);
    world.domains[0].raw.state = 1;
    let typed = Arc::new(Mutex::new(Vec::new()));
    let system = Arc::new(WithConsole {
        inner: FakeHypervisor::new(Connection::System, world),
        refuse,
        typed: typed.clone(),
    });
    let session = Arc::new(FakeHypervisor::new(Connection::Session, World::sample(1)));
    let mut machines = Machines::new(session, system.clone());
    press(&mut machines, 'c');
    machines.apply(Box::new(Tagged {
        connection: Connection::System,
        reply: run(system.as_ref(), Request::List),
    }));
    (machines, typed)
}

fn press(panel: &mut Machines, key: char) -> Vec<Job> {
    panel.handle_key(KeyCode::Char(key), Focus::Work)
}

async fn run_jobs(panel: &mut Machines, jobs: Vec<Job>) {
    let (tx, mut rx) = mpsc::channel(8);
    for job in jobs {
        job.into_future(tx.clone()).await;
    }
    drop(tx);
    while let Some(update) = rx.recv().await {
        panel.apply(update.message);
    }
}

fn notice(panel: &Machines) -> String {
    rust_i18n::set_locale("en-US");
    panel
        .active()
        .notice
        .as_ref()
        .map(|n| n.text.clone())
        .unwrap_or_default()
}

#[tokio::test]
async fn o_opens_the_console_of_a_running_machine_for_the_terminal() {
    let (mut panel, typed) = system(false);
    let jobs = press(&mut panel, 'o');
    assert_eq!(jobs.len(), 1);
    assert!(
        panel.take_stream().is_none(),
        "not before the job has opened it"
    );
    run_jobs(&mut panel, jobs).await;
    let mut stream = panel.take_stream().expect("the console is ready");
    assert_eq!(stream.title, "console: vm0");
    let mut printed = String::new();
    stream.output.read_to_string(&mut printed).unwrap();
    assert_eq!(printed, "SeaBIOS\r\n");
    stream.input.write_all(b"root\n").unwrap();
    assert_eq!(typed.lock().unwrap().as_slice(), b"root\n");
    assert!(panel.take_stream().is_none(), "it is given once");
}

#[test]
fn a_machine_that_is_not_running_has_no_console_and_nothing_is_asked() {
    let (mut panel, _) = system(false);
    press(&mut panel, 'j');
    let jobs = press(&mut panel, 'o');
    assert!(jobs.is_empty());
    assert!(notice(&panel).contains("not running"), "{}", notice(&panel));
}

#[test]
fn the_connection_without_a_console_says_so_and_asks_nothing() {
    let (mut panel, _) = system(false);
    press(&mut panel, 'c');
    let session = Arc::new(FakeHypervisor::new(Connection::Session, World::sample(1)));
    panel.apply(Box::new(Tagged {
        connection: Connection::Session,
        reply: run(session.as_ref(), Request::List),
    }));
    let jobs = press(&mut panel, 'o');
    assert!(jobs.is_empty());
    assert!(
        notice(&panel).contains("no serial console"),
        "{}",
        notice(&panel)
    );
}

#[tokio::test]
async fn a_refusal_of_polkit_says_which_rule_is_missing_and_gives_no_stream() {
    let (mut panel, _) = system(true);
    let jobs = press(&mut panel, 'o');
    run_jobs(&mut panel, jobs).await;
    assert!(panel.take_stream().is_none());
    assert!(notice(&panel).contains("open-device"), "{}", notice(&panel));
}

#[test]
fn the_answer_of_a_force_off_question_is_not_a_console_request() {
    let (mut panel, _) = system(false);
    press(&mut panel, 'f');
    assert!(panel.captures_text());
    assert!(press(&mut panel, 'o').is_empty());
    assert!(!panel.captures_text(), "the question was answered");
}

#[test]
fn o_is_among_the_shortcuts_and_in_the_help() {
    let (panel, _) = system(false);
    let keys: Vec<String> = panel
        .shortcuts()
        .iter()
        .flat_map(|group| group.shortcuts.iter().map(|s| s.keys.clone()))
        .collect();
    assert!(keys.iter().any(|k| k == "o"), "{keys:?}");
    assert!(panel.help().contains("o: console"));
}
