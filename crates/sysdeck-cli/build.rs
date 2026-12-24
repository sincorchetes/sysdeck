//! Tells the crate which commit it was built from: the `SYSDECK_COMMIT` of the environment (what a
//! build without `.git` is given, as the Nix packages do) or else `git rev-parse`. With neither,
//! nothing is set and the programs say `unknown`.

#[path = "src/commit.rs"]
mod commit;

use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=SYSDECK_COMMIT");
    let found = env::var("SYSDECK_COMMIT")
        .ok()
        .and_then(|raw| commit::clean(&raw))
        .or_else(|| git(&["rev-parse", "--short=8", "HEAD"]).and_then(|raw| commit::clean(&raw)));
    if let Some(commit) = found {
        println!("cargo:rustc-env=SYSDECK_BUILD_COMMIT={commit}");
    }
    // A new commit moves HEAD or the log of HEAD; `--git-path` is also right in a worktree, where
    // `.git` is a file.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", name]) {
            println!("cargo:rerun-if-changed={}", path.trim());
        }
    }
}

fn git(arguments: &[&str]) -> Option<String> {
    let folder = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR")?);
    let output = Command::new("git")
        .args(arguments)
        .current_dir(folder)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}
