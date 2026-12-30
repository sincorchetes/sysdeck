//! For the tests of the services and their clients (feature `testing`): a probe that runs in the
//! test program, with the user's own build standing in for root's. Never in a service.

use std::{fs, os::unix::fs::MetadataExt, path::Path, sync::Arc, thread, time::Duration};

use crate::{Probe, channel, serve};

/// The file name of this program and the user it is kept by, if it is kept as an installed one
/// is (written by nobody else, in a folder written by nobody else). `None` otherwise: then nothing
/// is let in at a door, and a test that needs it has nothing to try.
pub fn this_program() -> Option<(&'static str, u32)> {
    let exe = std::env::current_exe().ok()?;
    let file = fs::metadata(&exe).ok()?;
    let folder = fs::metadata(exe.parent()?).ok()?;
    if (file.mode() | folder.mode()) & 0o022 != 0 {
        return None;
    }
    let name: &'static str = exe.file_name()?.to_str()?.to_owned().leak();
    Some((name, file.uid()))
}

/// A probe that tells the programs named `name` that `trusted` keeps, served on a thread of the
/// test.
pub fn probe(trusted: u32, name: &'static str) -> Arc<Probe> {
    let (ours, theirs) = channel::pair().expect("a channel to the probe");
    channel::bound_the_wait(&ours, Duration::from_secs(20)).expect("a bounded wait");
    thread::spawn(move || serve::serve(&theirs, Path::new("/proc"), trusted, &[name]));
    Arc::new(Probe::over(ours, None))
}

/// A probe that tells this program, if it is kept as an installed one is.
pub fn probe_of_this_program() -> Option<Arc<Probe>> {
    let (name, trusted) = this_program()?;
    Some(probe(trusted, name))
}
