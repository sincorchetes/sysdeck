//! The real rule, with a probe of the test: the bus says which process a connection is, and the
//! probe whether that process runs a file of the name that the trusted user installed.

use std::{os::unix::fs::MetadataExt, path::Path, thread, time::Duration};

use sysdeck_owners::{Probe, channel, serve::serve};
use sysdeck_testutil::PrivateBus;

use super::*;

/// A probe of the test, served by a thread of it, that tells the files named `asked` that
/// `trusted` installed.
fn probe(trusted: u32, asked: &'static str) -> Arc<Probe> {
    let (ours, theirs) = channel::pair().unwrap();
    // Long: the probe hashes the file of this test, which is large and not optimized.
    channel::bound_the_wait(&ours, Duration::from_secs(180)).unwrap();
    thread::spawn(move || serve(&theirs, Path::new("/proc"), trusted, &[asked]));
    Arc::new(Probe::over(ours, None))
}

/// The file name of this test, whose it is, and whether the file and its folder are as an
/// installed program must be (a folder of builds that the group can write is not).
fn this_program() -> (&'static str, u32, bool) {
    let exe = std::env::current_exe().unwrap();
    let name: &'static str = exe.file_name().unwrap().to_str().unwrap().to_owned().leak();
    let file = std::fs::metadata(&exe).unwrap();
    let folder = std::fs::metadata(exe.parent().unwrap()).unwrap();
    let kept = (file.mode() | folder.mode()) & 0o022 == 0 && file.uid() == folder.uid();
    (name, file.uid(), kept)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_connection_is_the_prompter_only_if_the_probe_says_it_runs_the_installed_file() {
    let bus = PrivateBus::start();
    let asked = bus.connect().await;
    let caller = bus.connect().await;
    let own = caller.unique_name().unwrap().to_string();
    let (name, me, kept) = this_program();

    let installed = Installed::named(asked.clone(), probe(me, name), name);
    assert_eq!(installed.is_the_prompter(&own).await, kept);

    // The probe says yes to this file under another name, and the file is not named so.
    let misnamed = Installed::named(asked.clone(), probe(me, name), PROGRAM);
    assert!(!misnamed.is_the_prompter(&own).await);

    let other_name = Installed::named(asked.clone(), probe(me, PROGRAM), PROGRAM);
    assert!(!other_name.is_the_prompter(&own).await);
    let other_user = Installed::named(asked.clone(), probe(me + 1, name), name);
    assert!(!other_user.is_the_prompter(&own).await);
    let no_probe = Installed::named(asked.clone(), Arc::new(Probe::gone()), name);
    assert!(!no_probe.is_the_prompter(&own).await);
    assert!(!installed.is_the_prompter(":1.99999").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_probe_that_was_given_no_name_tells_nobody_to_be_the_prompter() {
    let bus = PrivateBus::start();
    let caller = bus.connect().await;
    let own = caller.unique_name().unwrap().to_string();
    let (_, me, _) = this_program();
    let (ours, theirs) = channel::pair().unwrap();
    thread::spawn(move || serve(&theirs, Path::new("/proc"), me, &[]));
    let name = this_program().0;
    let probe = Arc::new(Probe::over(ours, None));
    let installed = Installed::named(bus.connect().await, probe, name);
    assert!(!installed.is_the_prompter(&own).await);
}
