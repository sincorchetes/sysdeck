//! The request both files of the tests of the restore socket build.

#![allow(clippy::unwrap_used)]

use sysdeck_backup_snap::RunId;
use sysdeck_backup_wire::RestoreRequest;

pub fn request() -> RestoreRequest {
    RestoreRequest {
        run: RunId::new(0xab),
        snapshot: "a".repeat(64),
        id: "0123456789abcdef".repeat(4),
        uid: 1000,
        gid: 100,
        path: "/home/alice/docs".to_owned(),
    }
}

pub fn line(request: &RestoreRequest) -> String {
    request.encode().trim_end().to_owned()
}
