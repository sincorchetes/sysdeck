use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

use super::*;

fn me() -> u32 {
    rustix::process::getuid().as_raw()
}

/// A line of `maps` for the file at `path`, as the kernel writes it, with `perms`.
fn line_for(path: &Path, perms: &str) -> String {
    let meta = fs::metadata(path).unwrap();
    let dev = meta.dev();
    format!(
        "7f00-7f10 {perms} 00000000 {:02x}:{:02x} {} {}",
        rustix::fs::major(dev),
        rustix::fs::minor(dev),
        meta.ino(),
        path.display()
    )
}

/// A folder of ours, removed with what is in it when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("sysdeck-looks-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn file(&self, name: &str, mode: u32) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, b"x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_tracer_is_read_from_its_line_and_a_status_without_it_says_nothing() {
    assert_eq!(tracer_of(b"Name:\tx\nTracerPid:\t0\nUid:\t1\n"), Some(0));
    assert_eq!(tracer_of(b"TracerPid:\t4242\n"), Some(4242));
    assert_eq!(tracer_of(b"Name:\tx\n"), None);
    assert_eq!(tracer_of(b"TracerPid:\tx\n"), None);
    assert_eq!(tracer_of(&[0xff, 0xfe]), None);
}

#[test]
fn the_loader_may_be_told_only_of_paths_that_are_kept() {
    let scratch = Scratch::new("loader");
    let ours = scratch.file("lib.so", 0o644);
    let open = scratch.file("open.so", 0o666);
    let env = |pairs: &[&str]| pairs.join("\0").into_bytes();
    let kept = ours.display().to_string();
    assert_eq!(
        loader_told_of_what_is_not_kept(&env(&["HOME=/x", "TERM=y"]), me()),
        None
    );
    assert_eq!(
        loader_told_of_what_is_not_kept(&env(&[&format!("LD_PRELOAD={kept} libm.so.6")]), me()),
        None,
        "a bare name is looked for where libraries are"
    );
    let folder = scratch.0.display().to_string();
    assert_eq!(
        loader_told_of_what_is_not_kept(&env(&[&format!("LD_LIBRARY_PATH={folder}")]), me()),
        None
    );
    for bad in [
        format!("LD_PRELOAD={}", open.display()),
        format!("LD_AUDIT={kept}:{}", open.display()),
        format!("LD_PRELOAD=./{}", "lib.so"),
        format!("LD_LIBRARY_PATH={folder}:"),
        format!("LD_LIBRARY_PATH=::{folder}"),
        "LD_LIBRARY_PATH=/nonexistent".to_owned(),
    ] {
        assert!(
            loader_told_of_what_is_not_kept(&env(&["A=b", &bad]), me()).is_some(),
            "{bad}"
        );
    }
    // Kept by somebody who is neither root nor the trusted user.
    assert!(
        loader_told_of_what_is_not_kept(&env(&[&format!("LD_PRELOAD={kept}")]), me() + 1).is_some()
    );
}

#[test]
fn what_is_mapped_to_run_must_be_a_kept_file_at_its_path() {
    let this = std::env::current_exe().unwrap();
    let good = line_for(&this, "r-xp");
    assert_eq!(maps_run_what_is_not_kept(&good, me()), None);
    let kernel = "7fff-8000 r-xp 00000000 00:00 0                          [vdso]";
    let data = "7f00-7f10 rw-p 00000000 00:00 0 ";
    assert_eq!(
        maps_run_what_is_not_kept(&[good.as_str(), kernel, data].join("\n"), me()),
        None
    );
    let no_file = Some("run something that is no file at its path");
    let not_kept = Some("run a file that root does not keep");
    for (bad, why) in [
        ("7f00-7f10 r-xp 00000000 00:00 0 ".to_owned(), no_file),
        ("7f00-7f10 r-xp 00000000 00:00 0".to_owned(), no_file),
        (
            "7f00-7f10 rwxp 00000000 00:01 12 /memfd:jit (deleted)".to_owned(),
            no_file,
        ),
        ("7f00-7f10 r-xp 00000000 00:00 0 [heap]".to_owned(), no_file),
        (format!("{} (deleted)", line_for(&this, "r-xp")), no_file),
        (
            "7f00-7f10 r-xp 00000000 00:01 12 relative.so".to_owned(),
            no_file,
        ),
        ("not a line".to_owned(), Some("cannot be read as mappings")),
    ] {
        assert_eq!(maps_run_what_is_not_kept(&bad, me()), why, "{bad}");
    }
    let scratch = Scratch::new("maps");
    let open = scratch.file("open.so", 0o666);
    assert_eq!(
        maps_run_what_is_not_kept(&line_for(&open, "r-xp"), me()),
        not_kept
    );
    assert_eq!(
        maps_run_what_is_not_kept(&line_for(&this, "r-xp"), me() + 1),
        not_kept
    );
}

/// The paths of the mappings mean the same files only in the same mount namespace: a process in
/// one of its own, or one whose namespace cannot be read, is not looked through.
#[test]
fn the_mounts_are_shared_only_when_both_say_the_same_namespace() {
    let scratch = Scratch::new("mounts");
    let link = |who: &str, namespace: &str| {
        let folder = scratch.0.join(who).join("ns");
        fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink(namespace, folder.join("mnt")).unwrap();
        scratch.0.join(who)
    };
    let own = link("self", "mnt:[4026531841]");
    assert!(shares_the_mounts(&link("7", "mnt:[4026531841]"), &own));
    assert!(!shares_the_mounts(&link("8", "mnt:[4026532999]"), &own));
    assert!(!shares_the_mounts(&scratch.0.join("9"), &own));
    assert!(!shares_the_mounts(&own, &scratch.0.join("9")));
    // This process and itself, for real.
    assert!(shares_the_mounts(
        Path::new("/proc/self"),
        Path::new("/proc/self")
    ));
}

#[test]
fn a_file_is_read_up_to_its_bound_and_one_byte_more_is_refused() {
    let scratch = Scratch::new("bound");
    let path = scratch.0.join("four");
    fs::write(&path, b"abcd").unwrap();
    assert_eq!(read_bounded(&path, 4).unwrap(), b"abcd");
    assert_eq!(read_bounded(&path, 5).unwrap(), b"abcd");
    assert!(read_bounded(&path, 3).is_err());
    fs::write(&path, b"").unwrap();
    assert_eq!(read_bounded(&path, 0).unwrap(), b"");
}

/// A process whose file cannot be read for another reason than a private memory (it is gone, or
/// was never there) is not taken for one whose memory is private.
#[test]
fn a_process_with_no_file_to_read_is_not_private() {
    let scratch = Scratch::new("noexe");
    let folder = scratch.0.join("7");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("status"), "Name:\tx\nTracerPid:\t0\n").unwrap();
    assert_eq!(
        at_the_door(&scratch.0, 7, me(), &["x"]),
        Err(Denied::Unknown)
    );
    fs::write(folder.join("status"), "Name:\tx\nTracerPid:\t9\n").unwrap();
    assert_eq!(
        at_the_door(&scratch.0, 7, me(), &["x"]),
        Err(Denied::Unknown)
    );
}

/// The file `sleep` runs, which is root's, as an installed program is.
fn root_sleep() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap();
    let found = std::env::split_paths(&path)
        .map(|folder| folder.join("sleep"))
        .find(|candidate| candidate.is_file())
        .unwrap();
    fs::canonicalize(found).unwrap()
}

/// A process of root's file, with what it was started with, once it has run it.
fn started(file: &Path, preload: Option<&Path>) -> std::process::Child {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(file);
    command.arg0("sleep").arg("10").env_clear();
    if let Some(library) = preload {
        command.env("LD_PRELOAD", library);
    }
    let child = command.spawn().unwrap();
    let maps = format!("/proc/{}/maps", child.id());
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !fs::read_to_string(&maps).is_ok_and(|maps| maps.contains("libc.so"))
        && std::time::Instant::now() < end
    {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child
}

/// `LD_PRELOAD` of a library of the user into root's program: the program is root's, and what
/// runs in it is not, so it does not come in. The same program with nothing preloaded does.
#[test]
fn a_root_program_with_a_library_of_the_user_preloaded_is_not_let_in() {
    let file = root_sleep();
    if fs::metadata(&file).unwrap().uid() != ROOT {
        return;
    }
    let name: &'static str = file
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned()
        .leak();
    let own = fs::read_to_string("/proc/self/maps").unwrap();
    let library = own
        .lines()
        .filter_map(|line| line.split_whitespace().nth(5))
        .find(|path| path.contains("libgcc_s"))
        .expect("a library of this program to copy");
    let scratch = Scratch::new("preload");
    let copy = scratch.0.join("libgcc_s.so.1");
    fs::copy(library, &copy).unwrap();

    let mut clean = started(&file, None);
    let look = at_the_door(Path::new("/proc"), clean.id(), ROOT, &[name]);
    let _ = (clean.kill(), clean.wait());
    assert_eq!(look, Ok(Look::Owner));

    let mut preloaded = started(&file, Some(&copy));
    let look = at_the_door(Path::new("/proc"), preloaded.id(), ROOT, &[name]);
    let _ = (preloaded.kill(), preloaded.wait());
    assert_eq!(look, Err(Denied::Unknown));
}

#[test]
fn this_process_is_let_in_and_a_name_that_is_not_an_owner_is_not() {
    let this = std::env::current_exe().unwrap();
    let name: &str = this.file_name().unwrap().to_str().unwrap();
    let pid = std::process::id();
    let folder = fs::metadata(this.parent().unwrap()).unwrap();
    let file = fs::metadata(&this).unwrap();
    let kept = (file.mode() | folder.mode()) & 0o022 == 0;
    let look = at_the_door(Path::new("/proc"), pid, me(), &[name]);
    // Under a build folder that others can write, or a run with a preload, it is not.
    if kept && std::env::var_os("LD_PRELOAD").is_none() {
        assert_eq!(look, Ok(Look::Owner));
    }
    assert!(at_the_door(Path::new("/proc"), pid, me(), &["sysdeck"]).is_err());
    assert_eq!(
        at_the_door(Path::new("/proc"), u32::MAX, me(), &[name]),
        Err(Denied::Unknown)
    );
}
