//! The calls of the printing service (`org.sysdeck.Printing1`) that the tests make. What it says
//! is written as Rust writes it (`(1, "urn:uuid:…", "vm", …)`), and an error of the service by its
//! name, which the tests look for.

use sysdeck_core::printing_service::PrintingProxy;
use zbus::Connection;

use super::{Failure, text, unit};

/// `method` with `args` (`args[0]` is the signature, as `busctl` takes it) on `owner`.
pub async fn call(owner: &Connection, method: &str, args: &[String]) -> Result<String, Failure> {
    let printing = PrintingProxy::new(owner).await?;
    let said = match method {
        "Status" => printing.status().await.map(|status| format!("{status:?}")),
        "ListPrinters" => printing
            .list_printers()
            .await
            .map(|rows| format!("{rows:?}")),
        "ListPrinterDetails" => printing
            .list_printer_details()
            .await
            .map(|rows| format!("{rows:?}")),
        "ListJobs" => printing.list_jobs().await.map(|rows| format!("{rows:?}")),
        "Cancel" | "Hold" | "Release" | "Retry" => {
            let (printer, id, uuid) = (text(args, 1)?, text(args, 2)?.parse()?, text(args, 3)?);
            match method {
                "Cancel" => printing.cancel(printer, id, uuid).await,
                "Hold" => printing.hold(printer, id, uuid).await,
                "Release" => printing.release(printer, id, uuid).await,
                _ => printing.retry(printer, id, uuid).await,
            }
            .map(unit)
        }
        other => return Err(format!("{other} is not a method this tool calls").into()),
    };
    said.map_err(named)
}

/// An error of the service with its name first, as `busctl` writes it.
fn named(error: zbus::Error) -> Failure {
    match error {
        zbus::Error::MethodError(name, detail, _) => {
            format!("{name}: {}", detail.unwrap_or_default()).into()
        }
        other => other.into(),
    }
}
