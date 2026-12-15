//! `sysdeck-wm --check [FILE...]`: reads the files of the configuration the way the compositor
//! does and says everything that is wrong in them, with the line. It starts nothing and
//! opens no display, so it is for a change that is not tried yet, or for a machine that is
//! set up from a distance. Without names it looks at `wm.conf` and `wm-rules.conf` of the user.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use sysdeck_monitors::Folders;

use crate::policy::Policy;
use crate::rules::{Problem, Rules};
use crate::ruling::read;
use crate::wmconf::WmConf;

/// The file of the rules of windows has its own words; any other file is `wm.conf`.
const RULES: &str = "wm-rules.conf";
/// And the file of the administrator, which `--check /etc/sysdeck/wm-policy.conf` reads.
const POLICY: &str = "wm-policy.conf";

/// Everything that is wrong in `text`, read as the file `name` would be.
pub fn problems_of(name: &str, text: &str) -> Vec<Problem> {
    let found = match name {
        RULES => Rules::parse(text).err(),
        POLICY => Policy::parse(text).err(),
        _ => WmConf::parse(text).err(),
    };
    found.unwrap_or_default()
}

fn defaults() -> Vec<PathBuf> {
    Folders::user_config()
        .map(|folder| vec![folder.join("wm.conf"), folder.join(RULES)])
        .unwrap_or_default()
}

/// What one file comes to: the mistakes with their lines, or why it was not read. `None` when
/// the file is not there, which is a configuration with nothing in it.
fn look(path: &Path) -> Option<Result<Vec<Problem>, String>> {
    if !path.exists() {
        return None;
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    Some(match read(path) {
        Ok(text) => Ok(problems_of(name, &text)),
        Err(error) => Err(error.to_string()),
    })
}

pub fn run(named: &[OsString]) -> ExitCode {
    let paths: Vec<PathBuf> = match named.is_empty() {
        true => defaults(),
        false => named.iter().map(PathBuf::from).collect(),
    };
    if paths.is_empty() {
        eprintln!("sysdeck-wm: there is no folder of the configuration to look at");
        return ExitCode::FAILURE;
    }
    let mut wrong = false;
    for path in &paths {
        match look(path) {
            None => println!("{}: not there, nothing to check", path.display()),
            Some(Ok(problems)) if problems.is_empty() => println!("{}: fine", path.display()),
            Some(Ok(problems)) => {
                wrong = true;
                for problem in problems {
                    println!("{}:{}: {}", path.display(), problem.line, problem.what);
                }
            }
            Some(Err(why)) => {
                wrong = true;
                println!("{}: not read: {why}", path.display());
            }
        }
    }
    match wrong {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    }
}

#[cfg(test)]
mod tests;
