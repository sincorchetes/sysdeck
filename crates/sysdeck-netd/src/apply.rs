//! Having the machine use the files, as `netplan apply` does, asked of systemd and `networkd`:
//! reload systemd (netplan's generator), run `netplan-configure.service` where there is one,
//! and reload `networkd`. The packaging's polkit rule allows the service user just these.

use std::{future::Future, time::Duration};

use zbus::{Connection, OwnedObjectPath, Proxy};

const UNIT: &str = "netplan-configure.service";
const POLLS: u32 = 100;
const BETWEEN: Duration = Duration::from_millis(200);

pub trait Apply {
    /// `interface` is the one that changed.
    fn apply(&self, interface: &str) -> impl Future<Output = Result<(), String>> + Send;
}

pub struct Systemd(pub Connection);

fn reason(error: impl std::fmt::Display) -> String {
    error
        .to_string()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

impl Systemd {
    async fn proxy(
        &self,
        service: &'static str,
        path: &str,
        interface: &'static str,
    ) -> Result<Proxy<'static>, String> {
        Proxy::new(&self.0, service, path.to_owned(), interface)
            .await
            .map_err(reason)
    }

    async fn manager(&self) -> Result<Proxy<'static>, String> {
        self.proxy(
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )
        .await
    }

    async fn unit_property(&self, path: &str, name: &str) -> Result<String, String> {
        let unit = self
            .proxy(
                "org.freedesktop.systemd1",
                path,
                "org.freedesktop.systemd1.Unit",
            )
            .await?;
        unit.get_property(name).await.map_err(reason)
    }

    /// The number of the job the unit is waiting for; 0 when there is none.
    async fn job_of(&self, path: &str) -> Result<u32, String> {
        let unit = self
            .proxy(
                "org.freedesktop.systemd1",
                path,
                "org.freedesktop.systemd1.Unit",
            )
            .await?;
        let job: (u32, OwnedObjectPath) = unit.get_property("Job").await.map_err(reason)?;
        Ok(job.0)
    }

    /// Newer netplan writes the files of `networkd` from this unit; older, from its generator.
    async fn configure(&self) -> Result<(), String> {
        let manager = self.manager().await?;
        let path: OwnedObjectPath = manager.call("LoadUnit", &(UNIT,)).await.map_err(reason)?;
        if self.unit_property(path.as_str(), "LoadState").await? != "loaded" {
            return Ok(());
        }
        let _job: OwnedObjectPath = manager
            .call("RestartUnit", &(UNIT, "replace"))
            .await
            .map_err(reason)?;
        // The unit says `active` from before until the job has run: wait for the job.
        for _ in 0..POLLS {
            tokio::time::sleep(BETWEEN).await;
            if self.job_of(path.as_str()).await? == 0 {
                let state = self.unit_property(path.as_str(), "ActiveState").await?;
                return match state.as_str() {
                    "failed" => Err("netplan could not use the configuration".into()),
                    _ => Ok(()),
                };
            }
        }
        Err("netplan took too long".into())
    }

    async fn networkd(&self, interface: &str) -> Result<(), String> {
        let networkd = self
            .proxy(
                "org.freedesktop.network1",
                "/org/freedesktop/network1",
                "org.freedesktop.network1.Manager",
            )
            .await?;
        let _: () = networkd.call("Reload", &()).await.map_err(reason)?;
        // An interface that was deleted has nothing left to reconfigure.
        let link: zbus::Result<(i32, OwnedObjectPath)> =
            networkd.call("GetLinkByName", &(interface,)).await;
        if let Ok((index, _)) = link {
            let _: () = networkd
                .call("ReconfigureLink", &(index,))
                .await
                .map_err(reason)?;
        }
        Ok(())
    }
}

impl Apply for Systemd {
    async fn apply(&self, interface: &str) -> Result<(), String> {
        let _: () = self
            .manager()
            .await?
            .call("Reload", &())
            .await
            .map_err(reason)?;
        self.configure().await?;
        self.networkd(interface).await
    }
}
