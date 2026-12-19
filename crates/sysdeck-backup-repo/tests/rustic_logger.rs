//! If another logger was installed first, the warnings of the library cannot be heard, and a
//! backup that cannot tell whether it lost something is refused. Its own file: the logger is
//! global to the process.

mod common;

use common::Real;
use sysdeck_backup_repo::{BackupSpec, RepoError, Repository, contract::Harness};

struct Other;

impl log::Log for Other {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        false
    }
    fn log(&self, _: &log::Record<'_>) {}
    fn flush(&self) {}
}

#[test]
fn a_backup_is_refused_when_another_logger_holds_the_place() {
    log::set_logger(&Other).unwrap();
    let mut real = Real::new();
    real.put(&[("a.txt", b"a")]);
    let result = real.repo.backup(&BackupSpec::new(real.root()));
    assert_eq!(result, Err(RepoError::Internal));
    assert!(real.repo.snapshots().unwrap().is_empty());
}
