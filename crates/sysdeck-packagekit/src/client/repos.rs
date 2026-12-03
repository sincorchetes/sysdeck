//! The repositories: listed, enabled, disabled and removed. Adding one is not something
//! PackageKit does.

use super::{FILTER_NONE, ONLY_TRUSTED, PackageKit, SIMULATE, succeeded};
use crate::{
    collected::Collected,
    error::Error,
    model::Package,
    repo::{Repo, is_repo_id},
    transaction::{Limits, Options, run},
};

fn named(id: &str) -> Result<&str, Error> {
    if is_repo_id(id) {
        Ok(id)
    } else {
        Err(Error::Invalid("the id of a repository"))
    }
}

impl PackageKit {
    pub async fn repos(&self) -> Result<Vec<Repo>, Error> {
        Ok(self.read("GetRepoList", &(FILTER_NONE,)).await?.repos)
    }

    /// Enables or disables a repository. It is a key press that asks.
    pub async fn enable_repo(
        &self,
        id: &str,
        enabled: bool,
        options: Options,
    ) -> Result<Collected, Error> {
        let body = (named(id)?, enabled);
        run(
            &self.connection,
            "RepoEnable",
            &body,
            options,
            Limits::CHANGE,
        )
        .await
    }

    /// What removing a repository would take with it, without doing it.
    pub async fn plan_repo_removal(&self, id: &str) -> Result<Vec<Package>, Error> {
        let body = (SIMULATE | ONLY_TRUSTED, named(id)?, false);
        let done = run(
            &self.connection,
            "RepoRemove",
            &body,
            Options::default(),
            Limits::READ,
        )
        .await?;
        Ok(succeeded(done)?.packages)
    }

    /// Removes a repository, and not what was only needed by what came from it.
    pub async fn remove_repo(&self, id: &str, options: Options) -> Result<Collected, Error> {
        let body = (ONLY_TRUSTED, named(id)?, false);
        run(
            &self.connection,
            "RepoRemove",
            &body,
            options,
            Limits::CHANGE,
        )
        .await
    }
}

#[cfg(test)]
mod tests;
