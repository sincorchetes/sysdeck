//! What a transaction heard: its signals, turned into what the panels can use. Everything that
//! comes in is untrusted, so it is cleaned, cut and counted before it is kept.

use std::collections::HashSet;

use zbus::OwnedVariant;

use crate::{
    model::{
        Details, Exit, Info, MAX_LONG, MAX_PACKAGES, MAX_SUMMARY, MAX_URL, MAX_URLS, Package,
        PackageId, Progress, Restart, Status, UpdateDetail, clean,
    },
    repo::{MAX_REPOS, Repo},
};

/// What a transaction answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collected {
    pub packages: Vec<Package>,
    pub details: Vec<(Option<PackageId>, Details)>,
    pub updates: Vec<UpdateDetail>,
    pub repos: Vec<Repo>,
    /// The worst restart that a package asked for.
    pub restart: Restart,
    /// The error PackageKit reported, as its code and its words.
    pub error: Option<(u32, String)>,
    pub exit: Exit,
}

fn text(value: &OwnedVariant) -> String {
    <&str>::try_from(value)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn number(value: &OwnedVariant) -> u64 {
    u64::try_from(value)
        .or_else(|_| u32::try_from(value).map(u64::from))
        .unwrap_or(0)
}

fn urls(list: Vec<String>) -> Vec<String> {
    list.into_iter()
        .take(MAX_URLS)
        .map(|u| clean(&u, MAX_URL, false))
        .collect()
}

/// A package from its three fields, if its id is one.
fn package(info: u32, id: &str, summary: &str) -> Option<Package> {
    Some(Package {
        info: Info::of(info),
        id: PackageId::parse(id)?,
        summary: clean(summary, MAX_SUMMARY, false),
    })
}

type UpdateWire = (
    String,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    u32,
    String,
    String,
    u32,
    String,
    String,
);

fn update_detail(wire: UpdateWire) -> UpdateDetail {
    let (id, _, _, _, bugs, cves, restart, text, changelog, _, issued, updated) = wire;
    UpdateDetail {
        id: PackageId::parse(&id),
        text: clean(&text, MAX_LONG, true),
        changelog: clean(&changelog, MAX_LONG, true),
        restart: Restart::of(restart),
        issued: clean(&issued, 40, false),
        updated: clean(&updated, 40, false),
        cves: urls(cves),
        bugs: urls(bugs),
    }
}

fn details_of(
    dict: std::collections::HashMap<String, OwnedVariant>,
) -> (Option<PackageId>, Details) {
    let get = |key: &str| dict.get(key).map(text).unwrap_or_default();
    (
        PackageId::parse(&get("package-id")),
        Details {
            summary: clean(&get("summary"), MAX_SUMMARY, false),
            description: clean(&get("description"), MAX_LONG, true),
            license: clean(&get("license"), 80, false),
            url: clean(&get("url"), MAX_URL, false),
            size: dict.get("size").map(number).unwrap_or(0),
        },
    )
}

impl Collected {
    pub(crate) fn new() -> Self {
        Self {
            packages: vec![],
            details: vec![],
            updates: vec![],
            repos: vec![],
            restart: Restart::None,
            error: None,
            exit: Exit::Failed,
        }
    }

    fn add_package(&mut self, found: Option<Package>) {
        if let Some(p) = found
            && self.packages.len() < MAX_PACKAGES
        {
            self.packages.push(p);
        }
    }

    /// Keeps each package once. The apt backend sends a line for every version a repository
    /// holds, all of them named as the same one.
    fn drop_repeated_packages(&mut self) {
        let mut seen = HashSet::new();
        self.packages
            .retain(|p| seen.insert((p.info, p.id.clone())));
    }

    /// Takes in one signal of the transaction. Returns whether it was the last.
    pub(crate) fn take(
        &mut self,
        member: &str,
        message: &zbus::Message,
        progress: &mut Progress,
    ) -> bool {
        let body = message.body();
        match member {
            "Package" => {
                if let Ok((info, id, summary)) = body.deserialize::<(u32, String, String)>() {
                    self.add_package(package(info, &id, &summary));
                }
            }
            "Packages" => {
                if let Ok(list) = body.deserialize::<Vec<(u32, String, String)>>() {
                    for (info, id, summary) in list {
                        self.add_package(package(info, &id, &summary));
                    }
                }
            }
            "Details" => {
                if let Ok(dict) =
                    body.deserialize::<std::collections::HashMap<String, OwnedVariant>>()
                {
                    self.details.push(details_of(dict));
                }
            }
            "UpdateDetail" => {
                if let Ok(wire) = body.deserialize::<UpdateWire>() {
                    self.updates.push(update_detail(wire));
                }
            }
            "UpdateDetails" => {
                if let Ok(list) = body.deserialize::<Vec<UpdateWire>>() {
                    self.updates.extend(list.into_iter().map(update_detail));
                }
            }
            "RepoDetail" => {
                if let Ok((id, description, enabled)) = body.deserialize::<(String, String, bool)>()
                    && self.repos.len() < MAX_REPOS
                {
                    self.repos.extend(Repo::parse(&id, &description, enabled));
                }
            }
            "RequireRestart" => {
                if let Ok((kind, _)) = body.deserialize::<(u32, String)>() {
                    self.restart = self.restart.max(Restart::of(kind));
                }
            }
            "ErrorCode" => {
                if let Ok((code, details)) = body.deserialize::<(u32, String)>() {
                    self.error = Some((code, clean(&details, 400, false)));
                }
            }
            "Finished" => {
                if let Ok((exit, _)) = body.deserialize::<(u32, u32)>() {
                    self.exit = Exit::of(exit);
                }
                self.drop_repeated_packages();
                return true;
            }
            "Destroy" => return true,
            "PropertiesChanged" => {
                if let Ok((_, changed, _)) = body.deserialize::<(
                    String,
                    std::collections::HashMap<String, OwnedVariant>,
                    Vec<String>,
                )>() {
                    if let Some(status) = changed.get("Status") {
                        progress.status = Status::of(u32::try_from(status).unwrap_or(0));
                    }
                    if let Some(percent) = changed.get("Percentage") {
                        progress.percent = u8::try_from(number(percent)).ok().filter(|p| *p <= 100);
                    }
                }
            }
            _ => {}
        }
        false
    }
}

#[cfg(test)]
mod tests;
