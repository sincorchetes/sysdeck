//! What is checked about a new unit besides its own text: that the program is there and can be
//! run, that the folder exists, that the name is free and that a timer has a service to start.
//! `host` looks at the disk; `against` at what systemd lists. The panel asks both when a form is
//! sent, the job asks `host` again before it writes, and after writing systemd has the last word.

use std::{fs, os::unix::fs::PermissionsExt};

use rust_i18n::t;
use sysdeck_core::unit_file::NewUnit;

use crate::{files::UnitDir, model::Snapshot};

/// The field of a form a problem is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Command,
    WorkingDir,
    Starts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub field: Field,
    pub text: String,
}

fn problem(field: Field, text: String) -> Result<(), Problem> {
    Err(Problem { field, text })
}

/// What the disk says: a file of that name is not there, the program runs, the folder exists. A
/// path with a `%` is a specifier that systemd expands, so it cannot be looked at here.
pub fn host(unit: &NewUnit, dir: &UnitDir) -> Result<(), Problem> {
    if dir.has(&unit.file_name()) {
        return problem(
            Field::Name,
            t!("check_exists", file = unit.file_name()).into_owned(),
        );
    }
    let NewUnit::Service(spec) = unit else {
        return Ok(());
    };
    let program = spec.program();
    if !program.contains('%') {
        match fs::metadata(program) {
            Err(_) => {
                return problem(
                    Field::Command,
                    t!("check_no_program", path = program).into_owned(),
                );
            }
            Ok(m) if !m.is_file() => {
                return problem(
                    Field::Command,
                    t!("check_not_file", path = program).into_owned(),
                );
            }
            Ok(m) if m.permissions().mode() & 0o111 == 0 => {
                return problem(
                    Field::Command,
                    t!("check_not_executable", path = program).into_owned(),
                );
            }
            Ok(_) => {}
        }
    }
    let working = &spec.working_dir;
    if !working.is_empty()
        && !working.contains('%')
        && !fs::metadata(working).is_ok_and(|m| m.is_dir())
    {
        return problem(
            Field::WorkingDir,
            t!("check_no_dir", path = working).into_owned(),
        );
    }
    Ok(())
}

/// What the user's manager lists: no unit of that name yet, and the service a timer starts is one
/// that exists there (a timer of the user's manager cannot start a service of the system's).
pub fn against(unit: &NewUnit, snapshot: &Snapshot) -> Result<(), Problem> {
    let file = unit.file_name();
    let listed_service = |name: &str| snapshot.services.iter().any(|s| s.user && s.name == name);
    let taken = match unit {
        NewUnit::Service(_) => listed_service(&file),
        NewUnit::Timer(_) => snapshot.timers.iter().any(|t| t.user && t.name == file),
    };
    if taken {
        return problem(Field::Name, t!("check_listed", file = file).into_owned());
    }
    if let NewUnit::Timer(spec) = unit {
        let service = spec.service();
        if !listed_service(&service) {
            return problem(
                Field::Starts,
                t!("check_no_service", service = service).into_owned(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
