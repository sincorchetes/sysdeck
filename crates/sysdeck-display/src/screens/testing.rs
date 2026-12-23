//! What the tests of the monitors share: a folder of their own, a monitor, and a compositor
//! that has said it has that monitor.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, Ordering},
};

use sysdeck_monitors::{Entry, Folders, Wish, write};

use super::{
    model::{Mode, Screen, Settings},
    own::SysdeckWm,
};

pub const MODE: Mode = Mode {
    width: 2560,
    height: 1440,
    refresh: 143_912,
};

/// A folder of the test's own, taken away at the end.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("sysdeck-screens-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn desk_screen() -> Screen {
    Screen {
        name: "DP-1".into(),
        label: "External screen".into(),
        modes: vec![MODE],
        current: Some(MODE),
        current_scale: Some(1.0),
        now: Settings {
            on: true,
            size: None,
            rate: None,
            scale: None,
            side: None,
            rotation: None,
        },
        hdr: None,
    }
}

/// The compositor of a session in which `DP-1` is the only monitor, with its folders.
pub fn compositor_with_one_monitor(home: &TempDir) -> (SysdeckWm, Folders) {
    let folders = Folders {
        config: home.path().join("config"),
        session: home.path().join("session"),
    };
    let seen = Entry {
        name: "DP-1".to_owned(),
        wish: Wish::default(),
        now: Some(sysdeck_monitors::Mode {
            width: MODE.width,
            height: MODE.height,
            refresh: MODE.refresh,
        }),
        now_scale: Some(100),
        modes: Vec::new(),
    };
    write(&folders.seen(), &[seen]).unwrap();
    (SysdeckWm::at(folders.clone()), folders)
}
