//! The real rule, with a probe of the test: the bus says which process a connection is, the
//! probe which file it runs, and the file must be the trusted user's.

use std::{os::unix::fs::MetadataExt, path::Path, thread, time::Duration};

use sysdeck_owners::{Probe, channel, serve::serve};
use sysdeck_testutil::PrivateBus;

use super::*;

/// A probe of programs of the test, served by a thread of it.
fn probe() -> Arc<Probe> {
    let (ours, theirs) = channel::pair().unwrap();
    // Long: the probe hashes the file of this test, which is large and not optimized.
    channel::bound_the_wait(&ours, Duration::from_secs(60)).unwrap();
    thread::spawn(move || serve(&theirs, Path::new("/proc"), 0, &[]));
    Arc::new(Probe::over(ours, None))
}

/// The file name of this test, and whether the file and its folder are as an installed program
/// must be (a folder of builds that the group can write is not).
fn this_program() -> (&'static str, u32, bool) {
    let exe = std::env::current_exe().unwrap();
    let name: &'static str = exe.file_name().unwrap().to_str().unwrap().to_owned().leak();
    let file = std::fs::metadata(&exe).unwrap();
    let folder = std::fs::metadata(exe.parent().unwrap()).unwrap();
    let kept = (file.mode() | folder.mode()) & 0o022 == 0 && file.uid() == folder.uid();
    (name, file.uid(), kept)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_is_the_prompter_only_if_it_runs_the_file_that_the_trusted_user_installed() {
    let bus = PrivateBus::start();
    let asked = bus.connect().await;
    let caller = bus.connect().await;
    let own = caller.unique_name().unwrap().to_string();
    let (name, me, kept) = this_program();

    let installed = Installed::of(asked.clone(), probe(), name, me);
    assert_eq!(installed.is_the_prompter(&own).await, kept);

    let other_name = Installed::of(asked.clone(), probe(), "sysdeck-keyring-prompt", me);
    assert!(!other_name.is_the_prompter(&own).await);
    let other_user = Installed::of(asked.clone(), probe(), name, me + 1);
    assert!(!other_user.is_the_prompter(&own).await);
    let no_probe = Installed::of(asked.clone(), Arc::new(Probe::gone()), name, me);
    assert!(!no_probe.is_the_prompter(&own).await);
    assert!(!installed.is_the_prompter(":1.99999").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_prompter_that_root_installed_is_not_a_program_of_the_tests() {
    let bus = PrivateBus::start();
    let caller = bus.connect().await;
    let own = caller.unique_name().unwrap().to_string();
    let installed = Installed::new(bus.connect().await, probe());
    assert!(!installed.is_the_prompter(&own).await);
}
