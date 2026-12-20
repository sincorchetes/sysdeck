//! What a restore says while it goes: `PROGRESS` lines before the reply, as often as the class chooses
//! and never more than once in the time that it was told.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::{
    Progress, RestoreCounts, RestoreFailure, RestoreRequest, Restorer, decode_progress,
    decode_reply, encode_progress, serve_restore_telling,
};

fn request() -> RestoreRequest {
    RestoreRequest {
        run: RunId::new(0xab),
        snapshot: "a".repeat(64),
        id: "0123456789abcdef".repeat(4),
        uid: 1000,
        gid: 100,
        path: "/".to_owned(),
    }
}

/// Says that it has written one more file, `times` times, with `pause` between.
struct Telling {
    times: u64,
    pause: Duration,
}

impl Restorer for Telling {
    fn restore(
        &mut self,
        _: &RestoreRequest,
        progress: &mut dyn FnMut(Progress),
    ) -> Result<RestoreCounts, RestoreFailure> {
        for n in 1..=self.times {
            thread::sleep(self.pause);
            progress(Progress {
                files: n,
                bytes: n * 100,
            });
        }
        Ok(RestoreCounts {
            files: self.times,
            ..RestoreCounts::default()
        })
    }
}

/// Every line that the class says for one restore.
fn lines(telling: Telling, every: Duration) -> Vec<String> {
    let (mut near, far) = UnixStream::pair().unwrap();
    let class = thread::spawn(move || {
        let mut telling = telling;
        serve_restore_telling(&far, &mut telling, every, || {}).unwrap()
    });
    near.set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    near.write_all(request().encode().as_bytes()).unwrap();
    let mut said = Vec::new();
    for line in BufReader::new(&near).lines() {
        let line = line.unwrap();
        let last = line.starts_with("OK") || line.starts_with("ERR");
        said.push(line);
        if last {
            break;
        }
    }
    class.join().unwrap();
    said
}

#[test]
fn a_line_of_progress_is_two_numbers_and_reads_back() {
    let progress = Progress {
        files: 3,
        bytes: 4096,
    };
    assert_eq!(encode_progress(&progress), "PROGRESS files=3 bytes=4096\n");
    let said = encode_progress(&progress);
    assert_eq!(decode_progress(said.trim_end()).unwrap().unwrap(), progress);
}

#[test]
fn what_is_not_progress_is_not_taken_for_it_and_a_bad_line_is_an_error() {
    assert!(decode_progress("OK files=1").is_none());
    assert!(decode_progress("ERR failed").is_none());
    assert!(decode_progress("PROGRESSFILES").is_none());
    for bad in [
        "PROGRESS",
        "PROGRESS files=1",
        "PROGRESS bytes=1 files=1",
        "PROGRESS files=x bytes=1",
        "PROGRESS files=1 bytes=1 more=1",
        "PROGRESS files=-1 bytes=1",
    ] {
        assert!(decode_progress(bad).unwrap().is_err(), "{bad:?}");
    }
}

#[test]
fn a_restore_that_takes_time_tells_each_time_it_is_let_and_ends_with_the_reply() {
    let said = lines(
        Telling {
            times: 3,
            pause: Duration::from_millis(5),
        },
        Duration::ZERO,
    );
    assert_eq!(said.len(), 4, "{said:?}");
    for (n, line) in said[..3].iter().enumerate() {
        let n = n as u64 + 1;
        let told = decode_progress(line).unwrap().unwrap();
        assert_eq!(
            told,
            Progress {
                files: n,
                bytes: n * 100
            }
        );
    }
    assert_eq!(decode_reply(&said[3]).unwrap().unwrap().files, 3);
}

#[test]
fn the_class_does_not_tell_more_often_than_it_was_told_to_and_the_reply_is_never_lost() {
    let said = lines(
        Telling {
            times: 50,
            pause: Duration::ZERO,
        },
        Duration::from_secs(3600),
    );
    assert_eq!(
        said.len(),
        1,
        "a quick restore says only how it ended: {said:?}"
    );
    assert_eq!(decode_reply(&said[0]).unwrap().unwrap().files, 50);
}

#[test]
fn the_time_between_two_lines_is_at_least_what_was_asked() {
    let said = lines(
        Telling {
            times: 40,
            pause: Duration::from_millis(10),
        },
        Duration::from_millis(100),
    );
    let told = said.len() - 1;
    assert!(
        (2..=6).contains(&told),
        "about 400 ms at 100 ms each: {told} lines {said:?}"
    );
    let files: Vec<u64> = said[..told]
        .iter()
        .map(|l| decode_progress(l).unwrap().unwrap().files)
        .collect();
    assert!(
        files.windows(2).all(|w| w[0] < w[1]),
        "never backwards: {files:?}"
    );
}
