//! What the tests of the door stand on: a door served as the service would, the probes behind

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
//! it, and the files they look at.

use std::{
    fs,
    os::unix::{fs::MetadataExt, net::UnixListener},
    path::{Path, PathBuf},
    process::Child,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use sysdeck_owners::{
    Probe, channel,
    channel::Received,
    door::{self, Refused, Role},
    serve::serve,
};

/// A child that is killed when the test ends.
pub struct Running(pub Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A door in a folder of its own, with one connection let in or not, as the service would.
pub struct Door {
    folder: PathBuf,
    pub path: PathBuf,
    told: mpsc::Receiver<Result<Role, Refused>>,
}

impl Door {
    pub fn open(label: &str, probe: Probe) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-door-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("door.sock");
        let listener = UnixListener::bind(&path).unwrap();
        let (tell, told) = mpsc::channel();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let entered = door::enter(stream, Duration::from_secs(10), |role| {
                (role == Role::Owner).then_some(&probe)
            });
            let _ = tell.send(entered.map(|(role, _stream)| role));
        });
        Self { folder, path, told }
    }

    pub fn verdict(&self) -> Result<Role, Refused> {
        self.told.recv_timeout(Duration::from_secs(30)).unwrap()
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// A probe served by a thread of the test, for the files named `name` that `trusted` keeps.
pub fn probe(trusted: u32, name: &'static str) -> Probe {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_secs(20)).unwrap();
    thread::spawn(move || serve(&theirs, Path::new("/proc"), trusted, &[name]));
    Probe::over(ours, None)
}

/// The same, but each question waits until the process asked about runs `file`: the first look
/// of N-01 then comes after the `exec`, as an attacker that wins the race would have it.
pub fn probe_after_exec(trusted: u32, name: &'static str, file: PathBuf) -> Probe {
    let (ours, theirs) = channel::pair().unwrap();
    channel::bound_the_wait(&ours, Duration::from_secs(20)).unwrap();
    let (forward, real) = channel::pair().unwrap();
    thread::spawn(move || serve(&real, Path::new("/proc"), trusted, &[name]));
    thread::spawn(move || {
        let mut buffer = [0u8; 9];
        while let Ok(Received::Message { len, fd: Some(fd) }) =
            channel::receive(&theirs, &mut buffer)
        {
            let pid = u32::from_le_bytes(buffer[4..8].try_into().unwrap());
            let end = Instant::now() + Duration::from_secs(10);
            while fs::read_link(format!("/proc/{pid}/exe")).ok().as_deref() != Some(file.as_path())
                && Instant::now() < end
            {
                thread::sleep(Duration::from_millis(20));
            }
            use std::os::fd::AsFd;
            channel::send(&forward, &buffer[..len], Some(fd.as_fd())).unwrap();
            let mut reply = [0u8; 8];
            let Ok(Received::Message { len, .. }) = channel::receive(&forward, &mut reply) else {
                return;
            };
            channel::send(&theirs, &reply[..len], None).unwrap();
        }
    });
    Probe::over(ours, None)
}

/// The name, the user and whether this program is kept as an installed one must be.
pub fn this_program() -> (&'static str, u32, bool) {
    let exe = std::env::current_exe().unwrap();
    let name: &'static str = exe.file_name().unwrap().to_str().unwrap().to_owned().leak();
    let file = fs::metadata(&exe).unwrap();
    let folder = fs::metadata(exe.parent().unwrap()).unwrap();
    (name, file.uid(), (file.mode() | folder.mode()) & 0o022 == 0)
}

/// The file `sleep` runs, root's in a folder that only root can write, as an installed program.
pub fn stand_in() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    let found = std::env::split_paths(&path)
        .map(|folder| folder.join("sleep"))
        .find(|candidate| candidate.is_file())
        .unwrap();
    let file = fs::canonicalize(found).unwrap();
    let meta = fs::metadata(&file).unwrap();
    assert_eq!(meta.uid(), 0, "{} is not root's", file.display());
    file
}
