//! Starting a program as a transient unit of the user's systemd.

use std::sync::atomic::Ordering;

use sysdeck_core::{
    favorite_app::{valid_arg, valid_program},
    gpu_select,
};
use zbus::Variant;

use super::*;

impl SessionApps {
    /// Starts `program` in `app.slice`. With `gpu` (a PCI address), its environment says to
    /// draw on that card; the card is looked up again now, so one that was taken away since
    /// it was offered is refused instead of ignored.
    pub(super) async fn start_transient(
        &self,
        name: String,
        program: String,
        args: Vec<String>,
        gpu: Option<String>,
    ) -> Result<Outcome, Trouble> {
        if !valid_program(&program) || args.len() > 16 || !args.iter().all(|a| valid_arg(a)) {
            return Err(Trouble::Other(
                "refused malformed executable or arguments".into(),
            ));
        }
        let (search, sys) = (self.path_dirs.clone(), self.sys_root.clone());
        let egl = self.egl_dirs.clone();
        let prog_cl = program.clone();
        let (abs_bin, environment) = tokio::task::spawn_blocking(move || {
            let environment = match &gpu {
                Some(pci) => Some(
                    gpu_select::environment_for(&sys, &egl, pci)
                        .ok_or_else(|| "that graphics card is not available".to_owned())?,
                ),
                None => None,
            };
            resolve_executable(&prog_cl, &search).map(|bin| (bin, environment))
        })
        .await
        .map_err(|e| Trouble::Other(clean(&e.to_string())))?
        .map_err(|e| Trouble::Other(clean(&e)))?;

        let n = self.seq.fetch_add(1, Ordering::Relaxed);
        let unit = format!(
            "{UNIT_PREFIX}{}-{}-{n}.service",
            unit_slug(&name),
            std::process::id()
        );
        let desc = clean(&name);
        let mut argv: Vec<&str> = Vec::with_capacity(1 + args.len());
        argv.push(abs_bin.as_str());
        for a in &args {
            argv.push(a.as_str());
        }
        let mut props: Vec<(&str, Variant<'_>)> = vec![
            ("Description", Variant::from(desc.as_str())),
            ("Slice", Variant::from("app.slice")),
            ("CollectMode", Variant::from("inactive-or-failed")),
            (
                "ExecStart",
                Variant::from(vec![(abs_bin.as_str(), argv, false)]),
            ),
        ];
        if let Some(environment) = environment {
            props.push(("Environment", Variant::from(environment)));
        }
        let aux: Vec<(&str, Vec<(&str, Variant<'_>)>)> = Vec::new();
        let _: OwnedObjectPath = self
            .proxy()
            .await?
            .call("StartTransientUnit", &(unit.as_str(), "fail", props, aux))
            .await
            .map_err(trouble)?;
        Ok(Outcome::Launched(unit))
    }
}
