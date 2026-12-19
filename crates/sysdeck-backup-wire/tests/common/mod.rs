#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Class, Connect, serve};

pub fn uuid(n: u64) -> LvUuid {
    LvUuid::new(&format!("{n:038}")).unwrap()
}

pub fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

pub const SNAP: &str = "sysdeck-bak-20270115T080000Z-00000000000000ab";

pub fn pin() -> LvRef {
    LvRef {
        vg: name("vg0"),
        lv: name("data"),
        uuid: uuid(1),
    }
}

pub fn snap_ref() -> SnapRef {
    SnapRef {
        vg: name("vg0"),
        name: SnapshotName::parse(SNAP).unwrap(),
        uuid: uuid(7),
    }
}

pub fn plan(size: Option<u64>) -> Plan {
    Plan {
        origin: pin(),
        name: SnapshotName::parse(SNAP).unwrap(),
        size,
    }
}

pub fn origin(layer: Layer) -> Inspection {
    let pool = (layer == Layer::Thin).then_some(PoolUse {
        data: Tenths::percent(10),
        meta: Tenths::percent(5),
    });
    Inspection {
        at: pin(),
        bytes: 40 << 30,
        fs: FsKind::Xfs,
        layer,
        vg_free: 100 << 30,
        pool,
    }
}

/// A runner that also remembers what it was asked to mount with.
pub struct Spy {
    pub inner: FakeRunner,
    pub mounted_with: Vec<String>,
}

impl Spy {
    pub fn new(layer: Layer) -> Self {
        Self {
            inner: FakeRunner::new(origin(layer)),
            mounted_with: Vec::new(),
        }
    }
}

impl SnapshotRunner for Spy {
    fn inspect(&mut self, o: &LvRef) -> Result<Inspection, RunnerError> {
        self.inner.inspect(o)
    }
    fn create(&mut self, p: &Plan) -> Result<SnapRef, RunnerError> {
        self.inner.create(p)
    }
    fn activate(&mut self, s: &SnapRef) -> Result<(), RunnerError> {
        self.inner.activate(s)
    }
    fn mount(&mut self, s: &SnapRef, at: &Path, options: &str) -> Result<(), RunnerError> {
        self.mounted_with.push(options.to_owned());
        self.inner.mount(s, at, options)
    }
    fn usage(&mut self, s: &SnapRef) -> Result<Usage, RunnerError> {
        self.inner.usage(s)
    }
    fn unmount(&mut self, at: &Path) -> Result<(), RunnerError> {
        self.inner.unmount(at)
    }
    fn remove(&mut self, s: &SnapRef) -> Result<(), RunnerError> {
        self.inner.remove(s)
    }
}

impl Inventory for Spy {
    fn list(&mut self) -> Result<Vec<Seen>, RunnerError> {
        self.inner.list()
    }
    fn find(&mut self, vg: &LvmName, lv: &LvmName) -> Result<Option<Seen>, RunnerError> {
        self.inner.find(vg, lv)
    }
}

/// Every call is a new socket pair and a thread that serves it, as a class does with a connection.
/// Each call is served by the class that the request belongs to, and by no other.
pub struct Pairs {
    pub runner: Arc<Mutex<Spy>>,
    pub opened: Arc<Mutex<Vec<Class>>>,
}

impl Pairs {
    pub fn new(layer: Layer) -> Self {
        Self {
            runner: Arc::new(Mutex::new(Spy::new(layer))),
            opened: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Connect for Pairs {
    type Stream = UnixStream;

    fn open(&mut self, class: Class) -> io::Result<UnixStream> {
        self.opened.lock().unwrap().push(class);
        let (client, server) = UnixStream::pair()?;
        let runner = Arc::clone(&self.runner);
        thread::spawn(move || {
            let mut spy = runner.lock().unwrap();
            let _ = serve(class, &server, &server, &mut *spy);
        });
        Ok(client)
    }
}

/// A server that says what the test wants, whatever it was asked.
pub struct Script {
    pub reply: Vec<u8>,
    /// Keep the connection open and say nothing.
    pub hang: bool,
}

impl Connect for Script {
    type Stream = UnixStream;

    fn open(&mut self, _class: Class) -> io::Result<UnixStream> {
        let (client, mut server) = UnixStream::pair()?;
        let (reply, hang) = (self.reply.clone(), self.hang);
        thread::spawn(move || {
            let mut asked = Vec::new();
            let _ = (&server).take(4096).read_to_end(&mut asked);
            if hang {
                thread::sleep(Duration::from_secs(5));
            }
            let _ = server.write_all(&reply);
        });
        Ok(client)
    }
}

pub fn path(text: &str) -> PathBuf {
    PathBuf::from(text)
}
