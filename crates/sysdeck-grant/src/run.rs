//! What the program does with its command line, and what it says: `main` gives it the machine
//! (`Layout::system()`, whether it is root, its two outputs), and a test gives it a folder.

use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;

use crate::cli::{self, Verb};
use crate::{Grant, Layout, State, SystemdTmpfiles, Udev, Udevadm, disable, enable, state};

const NAME: &str = "sysdeck-grant";
/// The code a run ends with when what was asked could not be done.
pub const FAILED: u8 = 1;

struct Options {
    layout: Layout,
    program: Option<PathBuf>,
    udevadm: Option<PathBuf>,
}

fn options(mut layout: Layout, given: &[(String, String)]) -> Result<Options, &'static str> {
    let (mut program, mut udevadm) = (None, None);
    for (name, value) in given {
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err("a folder or a program is given by its full path");
        }
        match name.as_str() {
            "grants" => layout.grants = path,
            "tmpfiles-dir" => layout.tmpfiles = path,
            "systemd-tmpfiles" => program = Some(path),
            "udevadm" => udevadm = Some(path),
            _ => return Err("an option of this program"),
        }
    }
    Ok(Options {
        layout,
        program,
        udevadm,
    })
}

/// Reads the line and does what it asks. `layout` is where things are when no option says
/// otherwise; `is_root` is whether the one who runs it may give and take away. The result is the
/// code to end with.
pub fn run(
    args: &[OsString],
    layout: Layout,
    is_root: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let request = match cli::read(args, out, err) {
        Ok(request) => request,
        Err(code) => return code,
    };
    let options = match options(layout, &request.given) {
        Ok(options) => options,
        Err(why) => {
            let _ = writeln!(err, "{NAME}: {why}");
            return sysdeck_cli::USAGE;
        }
    };
    let grant = match request.verb {
        Verb::List => return list(&options.layout, out, err),
        Verb::Enable(grant) | Verb::Disable(grant) => grant,
    };
    if !is_root {
        let _ = writeln!(err, "{NAME}: enable and disable are for root");
        return FAILED;
    }
    let udevadm = options.udevadm.clone();
    let code = if matches!(request.verb, Verb::Enable(_)) {
        give(options, grant, out, err)
    } else {
        take(&options.layout, grant, out, err)
    };
    if code != sysdeck_cli::OK || grant.devices().is_empty() {
        return code;
    }
    rerun_udev(grant, Udevadm::find(udevadm).as_mut().map(|u| u as _), err)
}

/// Has udev run the rules of the devices of `grant` again, so that what it gives or takes back
/// is so now and not at the next boot.
fn rerun_udev(grant: Grant, udev: Option<&mut dyn Udev>, err: &mut dyn Write) -> u8 {
    let Some(udev) = udev else {
        return fail(
            grant,
            "udevadm was not found: say where with --udevadm",
            err,
        );
    };
    match udev.trigger(grant.devices()) {
        Ok(()) => sysdeck_cli::OK,
        Err(why) => {
            let why =
                format!("udevadm could not run the rules again ({why}): it is so at the next boot");
            fail(grant, &why, err)
        }
    }
}

fn list(layout: &Layout, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let mut code = sysdeck_cli::OK;
    for grant in Grant::ALL {
        match state(layout, grant) {
            Ok(found) => {
                let _ = writeln!(out, "{:<9} {}", grant.name(), found.words());
                if found == State::FromBefore {
                    let _ = writeln!(out, "{}", from_before(grant));
                }
            }
            Err(why) => code = fail(grant, &why.to_string(), err),
        }
    }
    code
}

/// What to do about a grant that a package before this one gave at install.
fn from_before(grant: Grant) -> String {
    format!(
        "          (given by a package before this one: enable {name} keeps it at every boot, \
         disable {name} takes it away)",
        name = grant.name()
    )
}

fn give(options: Options, grant: Grant, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Some(mut tmpfiles) = SystemdTmpfiles::find(options.program) else {
        let why = "systemd-tmpfiles was not found: say where with --systemd-tmpfiles";
        return fail(grant, why, err);
    };
    match enable(&options.layout, grant, &mut tmpfiles) {
        Ok(done) => {
            let _ = writeln!(
                out,
                "{}: on (paths written down as they were: {})",
                grant.name(),
                done.recorded
            );
            sysdeck_cli::OK
        }
        Err(why) => fail(grant, &why.to_string(), err),
    }
}

fn take(layout: &Layout, grant: Grant, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let done = match disable(layout, grant) {
        Ok(done) => done,
        Err(why) => return fail(grant, &why.to_string(), err),
    };
    let _ = writeln!(
        out,
        "{}: off (paths put back as they were: {}; taken back to root's group: {})",
        grant.name(),
        done.restored,
        done.taken_back
    );
    let mut code = sysdeck_cli::OK;
    for path in &done.skipped {
        let why = format!("{path} could not be put back: look at it by hand");
        code = fail(grant, &why, err);
    }
    code
}

fn fail(grant: Grant, why: &str, err: &mut dyn Write) -> u8 {
    let _ = writeln!(err, "{NAME}: {}: {why}", grant.name());
    FAILED
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn given(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    struct FakeUdev(Vec<Vec<String>>, Option<String>);

    impl Udev for FakeUdev {
        fn trigger(&mut self, subsystems: &[&str]) -> Result<(), String> {
            self.0
                .push(subsystems.iter().map(|s| (*s).to_owned()).collect());
            self.1.clone().map_or(Ok(()), Err)
        }
    }

    #[test]
    fn the_rules_of_the_devices_of_a_grant_are_run_again_or_it_says_why_not() {
        let mut udev = FakeUdev(Vec::new(), None);
        let mut err = Vec::new();
        let code = rerun_udev(Grant::Gpud, Some(&mut udev), &mut err);
        assert_eq!(
            (code, udev.0.clone()),
            (sysdeck_cli::OK, vec![vec!["hwmon".to_owned()]])
        );
        assert!(err.is_empty());

        let mut broken = FakeUdev(Vec::new(), Some("no".into()));
        assert_eq!(rerun_udev(Grant::Fand, Some(&mut broken), &mut err), FAILED);
        assert!(String::from_utf8_lossy(&err).contains("at the next boot"));
        let mut err = Vec::new();
        assert_eq!(rerun_udev(Grant::Powerd, None, &mut err), FAILED);
        assert!(String::from_utf8_lossy(&err).contains("--udevadm"));
    }

    #[test]
    fn nothing_given_leaves_the_places_of_the_layout() {
        let options = options(Layout::system(), &[]).unwrap();
        assert_eq!(
            options.layout.grants,
            PathBuf::from("/usr/share/sysdeck/grants")
        );
        assert_eq!(options.layout.tmpfiles, PathBuf::from("/etc/tmpfiles.d"));
        assert_eq!(options.layout.root, PathBuf::from("/"));
        assert!(options.program.is_none());
    }

    #[test]
    fn each_option_changes_its_own_place_and_the_last_one_wins() {
        let line = given(&[
            ("grants", "/a"),
            ("grants", "/g"),
            ("tmpfiles-dir", "/t"),
            ("systemd-tmpfiles", "/bin/st"),
        ]);
        let options = options(Layout::system(), &line).unwrap();
        assert_eq!(options.layout.grants, PathBuf::from("/g"));
        assert_eq!(options.layout.tmpfiles, PathBuf::from("/t"));
        assert_eq!(options.program, Some(PathBuf::from("/bin/st")));
        assert_eq!(options.layout.root, PathBuf::from("/"));
    }

    #[test]
    fn a_path_that_is_not_whole_or_an_option_of_another_program_is_refused() {
        for (name, value) in [
            ("grants", "g"),
            ("tmpfiles-dir", "./t"),
            ("systemd-tmpfiles", "systemd-tmpfiles"),
            ("grants", ""),
            ("root", "/x"),
        ] {
            let line = given(&[(name, value)]);
            assert!(options(Layout::system(), &line).is_err(), "{name}={value}");
        }
    }
}
