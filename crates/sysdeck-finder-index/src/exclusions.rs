//! What the walk does not enter: places that are large, that a program rebuilds, and that nobody looks
//! for a file in. A fixed list in this first version (`docs/design/finder.md`).

/// The places of the home that are left out, by their path from it.
const FROM_THE_HOME: [&str; 5] = [
    ".cache",
    ".cargo/registry",
    ".rustup",
    ".npm",
    ".local/share/Trash",
];

/// The directories that are left out wherever they are, by their name.
const ANYWHERE: [&str; 1] = ["node_modules"];

/// Whether the directory at `relative` (from the home) is not entered. `beside_a_manifest` is whether
/// its parent has a `Cargo.toml`: a folder called `target` is what a Rust project builds only then.
pub fn is_excluded(relative: &str, beside_a_manifest: bool) -> bool {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    FROM_THE_HOME.contains(&relative)
        || ANYWHERE.contains(&name)
        || is_git_objects(relative)
        || (name == "target" && beside_a_manifest)
}

/// The objects of a repository: `.git/objects` at the home or under any directory.
fn is_git_objects(relative: &str) -> bool {
    relative == ".git/objects" || relative.ends_with("/.git/objects")
}

#[cfg(test)]
mod tests;
