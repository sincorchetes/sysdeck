//! The calls of the clipboard history (`org.sysdeck.Clipboard1`) that the tests make.

use sysdeck_core::clipboard::ClipboardProxy;
use zbus::Connection;

use super::{Failure, quoted, text};

/// `method` with `args` (`args[0]` is the signature, as `busctl` takes it) on `owner`.
pub async fn call(owner: &Connection, method: &str, args: &[String]) -> Result<String, Failure> {
    let history = ClipboardProxy::new(owner).await?;
    Ok(match method {
        // `a(tsb) N ID "label" IMAGE...`, as `busctl` writes it.
        "List" => {
            let rows = history.list(text(args, 1)?.parse()?).await?;
            let mut said = format!("a(tsb) {}", rows.len());
            for (id, label, image) in rows {
                said.push_str(&format!(" {id} {} {image}", quoted(&label)));
            }
            said
        }
        "Paused" => format!("b {}", history.paused().await?),
        other => return Err(format!("{other} is not a method this tool calls").into()),
    })
}
