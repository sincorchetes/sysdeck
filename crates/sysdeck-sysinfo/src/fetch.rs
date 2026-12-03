//! The one request sysdeck makes to the network: the list of releases of Linux at kernel.org.
//!
//! **A documented exception to "everything goes through D-Bus and systemd"** (see AGENTS.md). It is
//! made only when the user presses the key that asks, never by itself and never at start; it sends
//! nothing but a GET with a generic `User-Agent` (no name, no machine, no identifier); the answer is
//! cut at 256 KiB; it takes ten seconds at most; redirects are not followed; and only `https` is
//! spoken, checked against the certificates of the system. The client is `ureq`, behind a trait so
//! tests never touch the network.

use std::time::Duration;

use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig},
};

/// The only address sysdeck asks.
pub const KERNEL_ORG: &str = "https://www.kernel.org/releases.json";
/// The most bytes of the answer that are read.
const MAX_BODY: u64 = 256 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);

/// Where the text of the releases comes from.
pub trait Fetch: Send + Sync {
    /// The body of the answer, or why there is none.
    fn get(&self) -> Result<String, String>;
}

pub struct Http {
    url: String,
    https_only: bool,
}

impl Http {
    pub fn kernel_org() -> Self {
        Self {
            url: KERNEL_ORG.to_owned(),
            https_only: true,
        }
    }

    /// A plain address on this machine, for the tests of the limits.
    #[cfg(test)]
    pub fn local(url: String) -> Self {
        Self {
            url,
            https_only: false,
        }
    }

    fn agent(&self) -> Agent {
        Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .max_redirects(0)
            .https_only(self.https_only)
            .user_agent("sysdeck")
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .build()
            .into()
    }
}

impl Fetch for Http {
    fn get(&self) -> Result<String, String> {
        let mut response = self
            .agent()
            .get(&self.url)
            .call()
            .map_err(|e| e.to_string())?;
        if response.status().as_u16() != 200 {
            return Err(format!(
                "kernel.org answered {}",
                response.status().as_u16()
            ));
        }
        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests;
