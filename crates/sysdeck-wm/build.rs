//! Tells the program which commit of the compositor it was built with, from the `Cargo.lock` that
//! pins it, so it is the same in a checkout and in a build without `.git`.

fn main() {
    println!("cargo:rerun-if-changed=Cargo.lock");
    let lock = std::fs::read_to_string("Cargo.lock").unwrap_or_default();
    if let Some(revision) = sysdeck_cli::lock::git_revision(&lock, "sysdeck-compositor") {
        println!("cargo:rustc-env=SYSDECK_COMPOSITOR_REV={revision}");
    }
}
