//! A cupsd that is a few fields, and the printers and jobs it holds, for the tests.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

use sysdeck_ipp::{
    Error, Job, JobId, JobState, Printer, PrinterName, PrinterState, SafeText, SubscriptionId,
    codes::Status,
};

use crate::cups::{Action, Cups};

pub const USER: &str = "alice";

fn safe(text: &str) -> SafeText {
    SafeText::new(text, 255)
}

pub fn printer(name: &str, state: PrinterState, reasons: &[&str]) -> Printer {
    Printer {
        name: PrinterName::new(name).unwrap(),
        state,
        state_reasons: reasons.iter().map(|reason| safe(reason)).collect(),
        accepting_jobs: true,
        shared: false,
        device_uri: None,
        info: SafeText::default(),
        location: SafeText::default(),
        make_and_model: SafeText::default(),
        uuid: None,
        state_change_time: None,
    }
}

pub fn job(id: i32, uuid: &str, printer: &str, state: JobState, reasons: &[&str]) -> Job {
    Job {
        id: JobId::new(id).unwrap(),
        printer: Some(PrinterName::new(printer).unwrap()),
        name: safe("report.pdf"),
        owner: safe(USER),
        state,
        state_reasons: reasons.iter().map(|reason| safe(reason)).collect(),
        size_kib: Some(12),
        created: Some(1000 + id),
        completed: None,
        uuid: Some(safe(uuid)),
        printer_state_message: SafeText::default(),
    }
}

pub fn refused(status: Status) -> Error {
    Error::Ipp {
        status,
        message: SafeText::default(),
    }
}

#[derive(Default)]
pub struct Fake {
    pub printers: Mutex<Vec<Printer>>,
    pub jobs: Mutex<Vec<Job>>,
    pub default: Mutex<Option<String>>,
    pub down: AtomicBool,
    pub acted: Mutex<Vec<(Action, i32)>>,
    pub act_fails_with: Mutex<Option<Status>>,
    pub subscribed: AtomicU32,
    pub renewed: AtomicU32,
    pub cancelled: Mutex<Vec<i32>>,
    pub job_fails_with: Mutex<Option<Status>>,
    pub refuses_subscription: AtomicBool,
    pub forgets_subscription: AtomicBool,
}

impl Fake {
    pub fn with(printers: Vec<Printer>, jobs: Vec<Job>) -> Self {
        Self {
            printers: Mutex::new(printers),
            jobs: Mutex::new(jobs),
            ..Self::default()
        }
    }

    fn up(&self) -> Result<(), Error> {
        if self.down.load(Ordering::SeqCst) {
            Err(Error::NotRunning)
        } else {
            Ok(())
        }
    }
}

impl Cups for Fake {
    fn printers(&self) -> Result<Vec<Printer>, Error> {
        self.up()?;
        Ok(self.printers.lock().unwrap().clone())
    }

    fn default_name(&self) -> Option<String> {
        self.default.lock().unwrap().clone()
    }

    fn jobs(&self) -> Result<Vec<Job>, Error> {
        self.up()?;
        Ok(self.jobs.lock().unwrap().clone())
    }

    fn job(&self, id: JobId) -> Result<Job, Error> {
        self.up()?;
        if let Some(status) = *self.job_fails_with.lock().unwrap() {
            return Err(refused(status));
        }
        let jobs = self.jobs.lock().unwrap();
        jobs.iter()
            .find(|job| job.id == id)
            .cloned()
            .ok_or_else(|| refused(Status::NOT_FOUND))
    }

    fn act(&self, action: Action, id: JobId) -> Result<(), Error> {
        self.up()?;
        if let Some(status) = *self.act_fails_with.lock().unwrap() {
            return Err(refused(status));
        }
        self.acted.lock().unwrap().push((action, id.get()));
        Ok(())
    }

    fn subscribe(&self, _: Duration) -> Result<SubscriptionId, Error> {
        self.subscribed.fetch_add(1, Ordering::SeqCst);
        if self.refuses_subscription.load(Ordering::SeqCst) {
            return Err(Error::NotRunning);
        }
        Ok(SubscriptionId::new(7).unwrap())
    }

    fn unsubscribe(&self, id: SubscriptionId) -> Result<(), Error> {
        self.cancelled.lock().unwrap().push(id.get());
        Ok(())
    }

    fn renew(&self, _: SubscriptionId, _: Duration) -> Result<(), Error> {
        self.renewed.fetch_add(1, Ordering::SeqCst);
        if self.forgets_subscription.load(Ordering::SeqCst) {
            return Err(refused(Status::NOT_FOUND));
        }
        Ok(())
    }
}
