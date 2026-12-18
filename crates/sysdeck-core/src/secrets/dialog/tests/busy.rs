//! A script that was just written is refused with "Text file busy" when another thread forks at
//! the wrong moment: these tests run it again, and show the race.

use super::*;

/// What `run` says, tried again while it says that the file is busy. A script that was just
/// written can be refused with "Text file busy" while other threads of the test run fork: the
/// child of such a fork still holds a copy of the file, open for writing, until it executes
/// something. That is the test and not the program, so it is tried again.
pub(super) fn run_again(
    program: &Path,
    request: &Request,
    wait: Duration,
) -> Result<Vec<(String, String)>, String> {
    let mut said = run(program, request, wait);
    for _ in 0..200 {
        if !said
            .as_ref()
            .is_err_and(|why| why.contains("Text file busy"))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        said = run(program, request, wait);
    }
    said
}

#[test]
fn a_script_that_was_just_written_runs_while_other_threads_fork() {
    let scratch = Scratch::new();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let forking: Vec<_> = (0..4)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = std::process::Command::new("true").status();
                }
            })
        })
        .collect();
    for n in 0..40 {
        let program = scratch.write(
            &format!("again-{n}"),
            "#!/bin/sh\nprintf 'k\\nv\\n\\n\\n'\n",
            0o755,
        );
        let said = run_again(&program, &request(), Duration::from_secs(10));
        assert_eq!(
            said,
            Ok(vec![("k".to_owned(), "v".to_owned())]),
            "round {n}"
        );
    }
    stop.store(true, Ordering::Relaxed);
    for thread in forking {
        thread.join().unwrap();
    }
}

#[tokio::test]
async fn asking_runs_it_off_the_thread_of_the_bus_and_gives_what_it_says() {
    let scratch = Scratch::new();
    let program = scratch.program("printf 'cookie\\nabc\\n\\n\\n'");
    // Tried again while the file is busy, as `run_again` does: other tests fork.
    let mut said = ask(program.clone(), request(), Duration::from_secs(10)).await;
    for _ in 0..200 {
        if !said
            .as_ref()
            .is_err_and(|why| why.contains("Text file busy"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        said = ask(program.clone(), request(), Duration::from_secs(10)).await;
    }
    assert_eq!(said, Ok(vec![("cookie".to_owned(), "abc".to_owned())]));
}
