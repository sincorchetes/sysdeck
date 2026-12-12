//! A niri of our own on a socket, and the monitor it has.

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
    thread,
};

use serde_json::{Value, json};

use super::{
    model::{Kind, Mode, Screen, Settings, Transform},
    niri::Niri,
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
        kind: Kind::Niri,
        name: "DP-1".into(),
        label: "Acme Wide".into(),
        modes: vec![MODE],
        current: Some(MODE),
        current_scale: Some(1.0),
        now: Settings {
            on: true,
            mode: Some(MODE),
            scale: Some(1.0),
            transform: Transform::Normal,
            position: Some((0, 0)),
            side: None,
            size: None,
            rate: None,
        },
    }
}

fn outputs() -> Value {
    json!({"Ok": {"Outputs": {"DP-1": {
        "name": "DP-1", "make": "Acme", "model": "Wide", "current_mode": 0,
        "modes": [{"width": 2560, "height": 1440, "refresh_rate": 143_912}],
        "logical": {"x": 0, "y": 0, "scale": 1.0, "transform": "Normal"},
    }}}})
}

pub struct FakeNiri {
    socket: PathBuf,
    asked: Arc<Mutex<Vec<Value>>>,
    _folder: TempDir,
}

impl FakeNiri {
    pub fn start() -> Self {
        Self::answering(json!({"Ok": {"OutputConfigChanged": "Applied"}}))
    }

    pub fn refusing(reason: &str) -> Self {
        Self::answering(json!({"Err": reason}))
    }

    fn answering(change: Value) -> Self {
        let folder = TempDir::new();
        let socket = folder.path().join("niri.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                let reply = if request == json!("Outputs") {
                    outputs()
                } else {
                    seen.lock().unwrap().push(request);
                    change.clone()
                };
                writeln!(stream, "{reply}").unwrap();
            }
        });
        Self {
            socket,
            asked,
            _folder: folder,
        }
    }

    pub fn client(&self) -> Niri {
        self.saving_in(None)
    }

    pub fn saving_in(&self, file: Option<PathBuf>) -> Niri {
        Niri::at(self.socket.clone(), file)
    }

    /// The changes asked for, in order.
    pub fn asked(&self) -> Vec<Value> {
        self.asked.lock().unwrap().clone()
    }
}
