//! A signal the kernel refuses goes to the signals service, as a job of the panel.

use std::sync::{Arc, Mutex};

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::{
    process::{ProcessUsage, RawProcess},
    signal::{Signal, SignalError},
};
use sysdeck_panel::Job;
use tokio::sync::mpsc;

use super::*;
use crate::{
    ID,
    signals::{Outcome, Target},
};

type Asked = Arc<Mutex<Vec<(Target, Signal)>>>;

/// A kernel that refuses with `kernel`, counting what it was asked.
struct RefusingKernel {
    kernel: Result<(), SignalError>,
    tried: Arc<Mutex<usize>>,
}

impl SignalSender for RefusingKernel {
    fn send(&self, _: &Target, _: Signal) -> Result<(), SignalError> {
        *self.tried.lock().unwrap() += 1;
        self.kernel.clone()
    }
}

/// A service that answers `result` without any bus, and remembers the request.
struct FakeService {
    result: Result<(), SignalError>,
    asked: Asked,
}

impl Escalator for FakeService {
    fn job(&self, target: Target, signal: Signal) -> Job {
        self.asked.lock().unwrap().push((target.clone(), signal));
        let result = self.result.clone();
        Job::new(ID, move |out| async move {
            out.send(Message::Signalled(Outcome {
                target,
                signal,
                result,
            }))
            .await;
        })
    }
}

fn process(pid: u32) -> ProcessUsage {
    ProcessUsage {
        io_rate: None,
        process: RawProcess {
            pid,
            name: format!("p{pid}"),
            command: format!("/bin/p{pid}"),
            start_ticks: u64::from(pid) * 1000,
            ..RawProcess::default()
        },
        cpu_percent: Some(0.0),
    }
}

fn panel(
    kernel: Result<(), SignalError>,
    service: Result<(), SignalError>,
) -> (TasksPanel, Asked, Arc<Mutex<usize>>) {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Processes(Ok((1..=3)
        .map(process)
        .collect()))));
    panel.view = View::Processes;
    let tried = Arc::new(Mutex::new(0));
    panel.sender = Box::new(RefusingKernel {
        kernel,
        tried: tried.clone(),
    });
    let asked = Asked::default();
    panel.escalator = Box::new(FakeService {
        result: service,
        asked: asked.clone(),
    });
    (panel, asked, tried)
}

/// Opens the menu on the first process, chooses SIGTERM and confirms. Returns the jobs.
fn send_sigterm(panel: &mut TasksPanel) -> Vec<Job> {
    let mut jobs = vec![];
    for code in [KeyCode::Char('K'), KeyCode::Enter, KeyCode::Char('y')] {
        jobs = panel.handle_key(code, Focus::Work);
    }
    jobs
}

/// Runs the job and hands what it reports to the panel, as the shell does.
async fn run(panel: &mut TasksPanel, job: Job) {
    let (tx, mut rx) = mpsc::channel(4);
    job.into_future(tx).await;
    let update = rx.recv().await.expect("the job reports");
    assert_eq!(update.panel, ID);
    panel.apply(update.message);
}

fn render(panel: &mut TasksPanel) -> String {
    let mut term = Terminal::new(TestBackend::new(110, 14)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

#[tokio::test]
async fn a_process_of_another_user_is_asked_of_the_service_and_the_outcome_comes_later() {
    let (mut panel, asked, tried) = panel(Err(SignalError::NotPermitted), Ok(()));

    let mut jobs = send_sigterm(&mut panel);

    assert_eq!(*tried.lock().unwrap(), 1, "the kernel goes first");
    assert_eq!(jobs.len(), 1);
    let target = Target {
        pid: 1,
        start_ticks: 1000,
        name: "p1".into(),
    };
    assert_eq!(*asked.lock().unwrap(), [(target.clone(), Signal::Term)]);
    assert_eq!(panel.processes.outcome, None, "nothing is claimed yet");
    assert!(panel.processes.menu.is_none());

    run(&mut panel, jobs.remove(0)).await;

    assert_eq!(
        panel.processes.outcome,
        Some(Outcome {
            target,
            signal: Signal::Term,
            result: Ok(())
        })
    );
    assert!(render(&mut panel).contains("SIGTERM sent to 1 (p1)"));
}

#[tokio::test]
async fn a_refusal_of_the_service_is_shown_above_the_table() {
    let (mut panel, _asked, _tried) =
        panel(Err(SignalError::NotPermitted), Err(SignalError::Denied));

    let mut jobs = send_sigterm(&mut panel);
    run(&mut panel, jobs.remove(0)).await;

    let out = render(&mut panel);
    assert!(out.contains("authentication refused or cancelled"), "{out}");
}

#[test]
fn what_the_kernel_settles_never_reaches_the_service() {
    for kernel in [
        Ok(()),
        Err(SignalError::Gone),
        Err(SignalError::Protected),
        Err(SignalError::Failed("boom".into())),
    ] {
        let (mut panel, asked, _tried) = panel(kernel.clone(), Ok(()));

        let jobs = send_sigterm(&mut panel);

        assert!(jobs.is_empty(), "{kernel:?}");
        assert!(asked.lock().unwrap().is_empty(), "{kernel:?}");
        assert_eq!(panel.processes.outcome.as_ref().unwrap().result, kernel);
    }
}
