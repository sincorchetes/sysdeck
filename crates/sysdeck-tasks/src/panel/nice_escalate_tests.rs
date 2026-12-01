//! A niceness the kernel refuses goes to the priority service, as a job of the panel.

use std::sync::{Arc, Mutex};

use ratatui::{Terminal, backend::TestBackend};
use sysdeck_core::host::{
    priority::{Nice, PriorityError},
    process::{ProcessUsage, RawProcess},
};
use sysdeck_panel::Job;
use tokio::sync::mpsc;

use super::*;
use crate::{ID, nice::NiceOutcome, signals::Target};

type Asked = Arc<Mutex<Vec<(Target, Nice)>>>;

/// A kernel that refuses with `kernel`, counting what it was asked.
struct RefusingKernel {
    kernel: Result<(), PriorityError>,
    tried: Arc<Mutex<usize>>,
}

impl NiceSetter for RefusingKernel {
    fn set(&self, _: &Target, _: Nice) -> Result<(), PriorityError> {
        *self.tried.lock().unwrap() += 1;
        self.kernel.clone()
    }
}

/// A service that answers `result` without any bus, and remembers the request.
struct FakeService {
    result: Result<(), PriorityError>,
    asked: Asked,
}

impl NiceEscalator for FakeService {
    fn job(&self, target: Target, nice: Nice) -> Job {
        self.asked.lock().unwrap().push((target.clone(), nice));
        let result = self.result.clone();
        Job::new(ID, move |out| async move {
            out.send(Message::Reprioritized(NiceOutcome {
                target,
                nice,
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
    kernel: Result<(), PriorityError>,
    service: Result<(), PriorityError>,
) -> (TasksPanel, Asked, Arc<Mutex<usize>>) {
    let mut panel = TasksPanel::new();
    let list = (1..=3).map(process).collect();
    panel.apply(Box::new(Message::Processes(Ok(list))));
    panel.view = View::Processes;
    let tried = Arc::new(Mutex::new(0));
    panel.nice_setter = Box::new(RefusingKernel {
        kernel,
        tried: tried.clone(),
    });
    let asked = Asked::default();
    panel.nice_escalator = Box::new(FakeService {
        result: service,
        asked: asked.clone(),
    });
    (panel, asked, tried)
}

/// Opens the menu on the first process, chooses -20 and confirms. Returns the jobs.
fn ask_for_the_greediest(panel: &mut TasksPanel) -> Vec<Job> {
    let mut jobs = vec![];
    for code in [KeyCode::Char('N'), KeyCode::Enter, KeyCode::Char('y')] {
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
    let mut term = Terminal::new(TestBackend::new(150, 14)).unwrap();
    term.draw(|f| panel.draw(f, f.area())).unwrap();
    term.backend().to_string()
}

fn first() -> Target {
    Target {
        pid: 1,
        start_ticks: 1000,
        name: "p1".into(),
    }
}

#[tokio::test]
async fn a_lower_niceness_is_asked_of_the_service_and_the_outcome_comes_later() {
    let (mut panel, asked, tried) = panel(Err(PriorityError::NotPermitted), Ok(()));

    let mut jobs = ask_for_the_greediest(&mut panel);

    assert_eq!(*tried.lock().unwrap(), 1, "the kernel goes first");
    assert_eq!(jobs.len(), 1);
    assert_eq!(*asked.lock().unwrap(), [(first(), Nice::ALL[0])]);
    assert_eq!(panel.processes.nice_outcome, None, "nothing is claimed yet");
    assert!(panel.processes.nice_menu.is_none());

    run(&mut panel, jobs.remove(0)).await;

    assert_eq!(
        panel.processes.nice_outcome,
        Some(NiceOutcome {
            target: first(),
            nice: Nice::ALL[0],
            result: Ok(())
        })
    );
    assert!(render(&mut panel).contains("Niceness of 1 (p1) set to -20"));
}

#[tokio::test]
async fn a_refusal_of_the_service_is_shown_above_the_table() {
    let (mut panel, _asked, _tried) =
        panel(Err(PriorityError::NotPermitted), Err(PriorityError::Denied));

    let mut jobs = ask_for_the_greediest(&mut panel);
    run(&mut panel, jobs.remove(0)).await;

    let out = render(&mut panel);
    assert!(out.contains("authentication refused or cancelled"), "{out}");
}

#[test]
fn what_the_kernel_settles_never_reaches_the_service() {
    for kernel in [
        Ok(()),
        Err(PriorityError::Gone),
        Err(PriorityError::Failed("boom".into())),
    ] {
        let (mut panel, asked, _tried) = panel(kernel.clone(), Ok(()));

        let jobs = ask_for_the_greediest(&mut panel);

        assert!(jobs.is_empty(), "{kernel:?}");
        assert!(asked.lock().unwrap().is_empty(), "{kernel:?}");
        assert_eq!(
            panel.processes.nice_outcome.as_ref().unwrap().result,
            kernel
        );
    }
}
