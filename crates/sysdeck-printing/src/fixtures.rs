//! What the tests of the crate share: printers, jobs and a backend that remembers what it was
//! asked.

use std::sync::Mutex;

use sysdeck_ipp::{
    Job, JobId, JobState, Ppd, PpdQuery, Printer, PrinterName, PrinterState, SafeText,
    wire::Attribute,
};

use crate::{
    backend::{Action, Failure, PrintBackend, Printers},
    change::Change,
    helper::NewPrinter,
};

fn text(raw: &str) -> SafeText {
    SafeText::new(raw, 255)
}

pub fn id(n: i32) -> JobId {
    JobId::new(n).unwrap()
}

pub fn printer(name: &str) -> Printer {
    Printer {
        name: PrinterName::new(name).unwrap(),
        state: PrinterState::Idle,
        state_reasons: vec![text("none")],
        accepting_jobs: true,
        shared: false,
        device_uri: None,
        info: text(""),
        location: text("Office"),
        make_and_model: text("Acme LaserJet"),
        uuid: None,
        state_change_time: None,
    }
}

pub fn job(n: i32, state: JobState) -> Job {
    Job {
        id: id(n),
        printer: PrinterName::new("hp").ok(),
        name: text("report.pdf"),
        owner: text("alice"),
        state,
        state_reasons: vec![text("none")],
        size_kib: Some(12),
        created: Some(1_000),
        completed: None,
        uuid: Some(text(&format!("urn:uuid:{n}"))),
        printer_state_message: text(""),
    }
}

/// A backend with fixed answers that remembers the actions it was asked for.
pub struct Fake {
    pub printers: Result<Printers, Failure>,
    pub jobs: Mutex<Result<Vec<Job>, Failure>>,
    pub acts: Mutex<Vec<(Action, i32)>>,
    pub act_result: Result<(), Failure>,
    pub reads: Mutex<usize>,
    /// What `attributes` answers, and the PDFs `print` was given with the name of the job.
    pub extra: Result<Vec<Attribute>, Failure>,
    pub prints: Mutex<Vec<(String, Vec<u8>, String)>>,
    pub print_result: Result<JobId, Failure>,
    /// The changes `change` was asked for, how many jobs `queued` counts and what `change` says.
    pub changes: Mutex<Vec<(Change, String)>>,
    pub queued: usize,
    pub change_result: Result<(), Failure>,
    /// A printer that takes the place of "hp" in what `printer` answers.
    pub replaced: Mutex<Option<Printer>>,
    pub adds: Mutex<Vec<NewPrinter>>,
    /// What `ppds` answers, and the queries it was asked.
    pub ppd_list: Result<Vec<Ppd>, Failure>,
    pub asked: Mutex<Vec<PpdQuery>>,
}

impl Fake {
    pub fn with_jobs(jobs: Vec<Job>) -> Self {
        Self {
            printers: Ok(Printers {
                list: vec![printer("hp")],
                default: PrinterName::new("hp").ok(),
            }),
            jobs: Mutex::new(Ok(jobs)),
            acts: Mutex::new(Vec::new()),
            act_result: Ok(()),
            reads: Mutex::new(0),
            extra: Ok(vec![]),
            prints: Mutex::new(Vec::new()),
            print_result: Ok(id(99)),
            changes: Mutex::new(Vec::new()),
            queued: 0,
            change_result: Ok(()),
            replaced: Mutex::new(None),
            adds: Mutex::new(Vec::new()),
            ppd_list: Ok(vec![]),
            asked: Mutex::new(Vec::new()),
        }
    }

    pub fn changed(&self) -> Vec<(Change, String)> {
        self.changes.lock().unwrap().clone()
    }

    pub fn acted(&self) -> Vec<(Action, i32)> {
        self.acts.lock().unwrap().clone()
    }

    pub fn reads(&self) -> usize {
        *self.reads.lock().unwrap()
    }
}

impl PrintBackend for Fake {
    fn printers(&self) -> Result<Printers, Failure> {
        *self.reads.lock().unwrap() += 1;
        self.printers.clone()
    }

    fn jobs(&self) -> Result<Vec<Job>, Failure> {
        *self.reads.lock().unwrap() += 1;
        self.jobs.lock().unwrap().clone()
    }

    fn job(&self, wanted: JobId) -> Result<Job, Failure> {
        self.jobs
            .lock()
            .unwrap()
            .clone()?
            .into_iter()
            .find(|job| job.id == wanted)
            .ok_or(Failure::Gone)
    }

    fn act(&self, action: Action, job: &Job) -> Result<(), Failure> {
        self.acts.lock().unwrap().push((action, job.id.get()));
        self.act_result
    }

    fn attributes(&self, _: &PrinterName, _: &[&str]) -> Result<Vec<Attribute>, Failure> {
        self.extra.clone()
    }

    fn print(&self, name: &PrinterName, pdf: &[u8], job_name: &str) -> Result<JobId, Failure> {
        self.prints
            .lock()
            .unwrap()
            .push((name.to_string(), pdf.to_vec(), job_name.to_owned()));
        self.print_result
    }

    fn printer(&self, name: &PrinterName) -> Result<Printer, Failure> {
        let listed = self.printers.clone()?.list;
        match self.replaced.lock().unwrap().clone() {
            Some(one) if listed.iter().any(|p| &p.name == name) => Ok(one),
            _ => listed
                .into_iter()
                .find(|p| &p.name == name)
                .ok_or(Failure::Gone),
        }
    }

    fn queued(&self, _: &PrinterName) -> Result<usize, Failure> {
        Ok(self.queued)
    }

    fn ppds(&self, query: &PpdQuery) -> Result<Vec<Ppd>, Failure> {
        self.asked.lock().unwrap().push(query.clone());
        self.ppd_list.clone()
    }

    fn add(&self, printer: &NewPrinter) -> Result<(), Failure> {
        self.adds.lock().unwrap().push(printer.clone());
        self.change_result
    }

    fn change(&self, change: Change, name: &PrinterName) -> Result<(), Failure> {
        self.changes
            .lock()
            .unwrap()
            .push((change, name.to_string()));
        self.change_result
    }
}
