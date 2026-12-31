//! The call of the watch of the backups (`org.sysdeck.BackupWatch1`) that the tests make.

use sysdeck_core::backup_watch::BackupWatchProxy;
use zbus::Connection;

use super::Failure;

/// `method` on `owner`.
pub async fn call(owner: &Connection, method: &str) -> Result<String, Failure> {
    let watch = BackupWatchProxy::new(owner).await?;
    match method {
        // `b(ybbtuuuuuy) REACHABLE HEALTH ...`, as `busctl` writes it.
        "Status" => {
            let (
                reachable,
                (health, running, has_age, age, sources, late, failing, offline, never, kept),
            ) = watch.status().await?;
            Ok(format!(
                "b(ybbtuuuuuy) {reachable} {health} {running} {has_age} {age} {sources} {late} {failing} {offline} {never} {kept}"
            ))
        }
        other => Err(format!("{other} is not a method this tool calls").into()),
    }
}
