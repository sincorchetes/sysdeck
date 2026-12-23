//! `Local` against a machine made of real files and real sockets: the list of volumes in a file,
//! a stand-in for the run behind the cycle socket, journals and locks, and a fake behind the
//! sockets of the classes.

use std::os::unix::net::UnixListener as StdListener;
use std::path::PathBuf;
use std::time::Duration;

use sysdeck_backup_cycle::Paths;
use sysdeck_backup_lvm::{FileJournal, RunLock};
use sysdeck_backup_snap::*;
use sysdeck_backup_wire::{Beginning, Class, CycleRequest, Refusal, serve};
use sysdeck_backupd::runs::{Local, Runs, Unreachable};
use sysdeck_testutil::TempDir;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
};

fn name(text: &str) -> LvmName {
    LvmName::new(text).unwrap()
}

struct Place {
    dir: TempDir,
    paths: Paths,
}

fn place(volumes: &str) -> Place {
    let dir = TempDir::new("backupd");
    let at = |p: &str| dir.path().join(p);
    let paths = Paths {
        state_dir: at("state"),
        mount_root: at("mnt"),
        snapshot_socket: at("snapshot.sock"),
        mount_socket: at("mount.sock"),
        zfs_snapshot_socket: at("zfs-snapshot.sock"),
        zfs_mount_socket: at("zfs-mount.sock"),
        btrfs_snapshot_socket: at("btrfs-snapshot.sock"),
        btrfs_mount_socket: at("btrfs-mount.sock"),
        cycle_socket: at("cycle.sock"),
        history: at("history"),
        volumes: at("volumes"),
        guests: at("guests"),
        guest_socket: at("guest.sock"),
    };
    std::fs::create_dir(&paths.state_dir).unwrap();
    std::fs::create_dir(&paths.mount_root).unwrap();
    std::fs::create_dir(&paths.history).unwrap();
    std::fs::write(&paths.volumes, volumes).unwrap();
    Place { dir, paths }
}

fn request() -> CycleRequest {
    CycleRequest::lvm(&name("vg0"), &name("data"))
}

/// A stand-in for the run: it answers what it is told to, after reading the request line.
async fn stand_in(
    path: PathBuf,
    answer: Vec<u8>,
    then_wait: bool,
) -> tokio::task::JoinHandle<String> {
    let listener = UnixListener::bind(path).unwrap();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        while stream.read(&mut byte).await.unwrap() == 1 && byte[0] != b'\n' {
            line.push(byte[0]);
        }
        let _ = stream.write_all(&answer).await;
        if then_wait {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        String::from_utf8(line).unwrap()
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_volumes_are_what_the_file_of_root_says_and_nothing_if_it_is_wrong() {
    let place = place("# the data\nvg0/data\nvg0/home\n");
    let local = Local::new(place.paths.clone());
    assert_eq!(local.volumes().await.unwrap(), ["vg0/data", "vg0/home"]);
    std::fs::write(&place.paths.volumes, "vg0\n").unwrap();
    assert_eq!(local.volumes().await, Err(Unreachable));
    std::fs::remove_file(&place.paths.volumes).unwrap();
    assert_eq!(local.volumes().await, Err(Unreachable));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_asked_with_one_line_and_its_first_line_is_all_that_is_read() {
    let place = place("vg0/data\n");
    let server = stand_in(
        place.paths.cycle_socket.clone(),
        b"OK run=00000000000000ab\n".to_vec(),
        true,
    )
    .await;
    let local = Local::new(place.paths.clone());
    let began = local.start(&request()).await.unwrap();
    assert_eq!(
        began,
        Beginning::Began(RunId::new(0xab)),
        "it does not wait for the run to end"
    );
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_request_that_reaches_the_run_is_exactly_the_line_of_the_protocol() {
    let place = place("vg0/data\n");
    let server = stand_in(
        place.paths.cycle_socket.clone(),
        b"ERR busy\n".to_vec(),
        false,
    )
    .await;
    let local = Local::new(place.paths.clone());
    assert_eq!(
        local.start(&request()).await.unwrap(),
        Beginning::Not(Refusal::Busy)
    );
    assert_eq!(server.await.unwrap(), "cycle vg=vg0 lv=data");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_not_the_beginning_of_a_run_is_nobody_answering() {
    for answer in [
        b"".to_vec(),
        b"OK".to_vec(),
        b"OK run=00000000000000ab".to_vec(),
        b"OK run=zz\n".to_vec(),
        b"hello\n".to_vec(),
        b"ERR whatever\n".to_vec(),
        vec![0xff, b'\n'],
        vec![b'a'; 100_000],
    ] {
        let place = place("vg0/data\n");
        let server = stand_in(place.paths.cycle_socket.clone(), answer.clone(), false).await;
        let local = Local::new(place.paths.clone()).with_wait(Duration::from_secs(5));
        assert_eq!(
            local.start(&request()).await,
            Err(Unreachable),
            "{:?}",
            &answer[..answer.len().min(20)]
        );
        server.abort();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_says_nothing_is_given_up_on_and_no_socket_is_no_run() {
    let place = place("vg0/data\n");
    let local = Local::new(place.paths.clone()).with_wait(Duration::from_millis(300));
    assert_eq!(
        local.start(&request()).await,
        Err(Unreachable),
        "nobody listens"
    );
    let server = stand_in(place.paths.cycle_socket.clone(), vec![], true).await;
    let started = std::time::Instant::now();
    assert_eq!(local.start(&request()).await, Err(Unreachable));
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_runs_are_the_journals_and_each_says_whether_its_lock_is_held() {
    let place = place("vg0/data\n");
    let journal = FileJournal::new(&place.paths.state_dir, &place.paths.mount_root);
    let mut journal = journal;
    for run in [1u64, 2] {
        let owned = Owned {
            vg: name("vg0"),
            snapshot: SnapshotName::new(1_800_000_000, RunId::new(run)).unwrap(),
            mount: None,
        };
        journal.record(RunId::new(run), &owned).unwrap();
    }
    let held = RunLock::take(&place.paths.state_dir, RunId::new(2)).unwrap();
    let local = Local::new(place.paths.clone());
    let mut runs = local.runs().await;
    runs.sort();
    assert_eq!(
        runs,
        ["run 0000000000000001 left", "run 0000000000000002 alive"]
    );
    drop(held);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sweep_goes_through_the_classes_and_says_counts_and_without_them_it_is_unreachable() {
    let place = place("vg0/data\n");
    let local = Local::new(place.paths.clone());
    assert_eq!(local.sweep().await, Err(Unreachable));
    let origin = Inspection {
        at: LvRef {
            vg: name("vg0"),
            lv: name("data"),
            uuid: LvUuid::new(&format!("{:038}", 1)).unwrap(),
        },
        bytes: 1 << 30,
        fs: FsKind::Xfs,
        layer: Layer::Classic,
        vg_free: 1 << 30,
        pool: None,
    };
    let fake = std::sync::Arc::new(std::sync::Mutex::new(FakeRunner::new(origin)));
    let orphan = "sysdeck-bak-20270115T080000Z-00000000000000ab";
    fake.lock().unwrap().seed(orphan, true, None);
    for (path, class) in [
        (&place.paths.snapshot_socket, Class::Snapshot),
        (&place.paths.mount_socket, Class::Mount),
    ] {
        let listener = StdListener::bind(path).unwrap();
        let fake = std::sync::Arc::clone(&fake);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut fake = fake.lock().unwrap();
                let _ = serve(class, &stream, &stream, &mut *fake);
            }
        });
    }
    assert_eq!(
        local.sweep().await.unwrap(),
        "removed=1 unmounted=0 kept=0 failed=0 lookalikes=0 journals=0"
    );
    assert!(fake.lock().unwrap().snapshots().is_empty());
    let _ = &place.dir;
}

/// zbus calls the service on an executor that has no Tokio reactor or clock, and `backupd` ran into
/// "there is no reactor running" in the first VM test: the futures of `Local` are driven here by a
/// plain thread that knows nothing of Tokio, with the `Local` made inside the runtime as in `main`.
fn block_on_without_tokio<T: Send + 'static>(
    future: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    std::thread::spawn(move || {
        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut context = Context::from_waker(&waker);
        let mut future = Box::pin(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(value) => return value,
                Poll::Pending => std::thread::park_timeout(Duration::from_secs(10)),
            }
        }
    })
    .join()
    .expect("the executor without Tokio did not panic")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_futures_work_on_an_executor_that_has_no_tokio_reactor() {
    let place = place("vg0/data\n");
    let server = stand_in(
        place.paths.cycle_socket.clone(),
        b"OK run=00000000000000ab\n".to_vec(),
        true,
    )
    .await;
    let local = Local::new(place.paths.clone());
    let began = block_on_without_tokio(async move { local.start(&request()).await });
    assert_eq!(began, Ok(Beginning::Began(RunId::new(0xab))));
    server.abort();
    let local = Local::new(place.paths.clone());
    let listed = block_on_without_tokio(async move { local.volumes().await });
    assert_eq!(listed, Ok(vec!["vg0/data".to_owned()]));
    let local = Local::new(place.paths.clone());
    assert_eq!(
        block_on_without_tokio(async move { local.runs().await }),
        Vec::<String>::new()
    );
    let local = Local::new(place.paths.clone());
    assert_eq!(
        block_on_without_tokio(async move { local.sweep().await }),
        Err(Unreachable)
    );
}
