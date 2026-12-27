//! What `sysdeck-ufw-run` does with one request. **The only place that starts ufw**, with an
//! argument list built by `sysdeck_core::ufw`, no shell and nothing from the environment.

use std::{path::Path, process::Command, time::Duration};

use sysdeck_backup_proc::{Error as Stopped, run_said};

use sysdeck_core::ufw::{
    delete_args, parse_added,
    protocol::{Reply, Request},
};

/// Runs ufw with these arguments and gives what it printed.
pub trait Ufw {
    fn run(&self, args: &[String]) -> Result<String, String>;
}

/// The ufw of the machine: Debian puts it in `sbin`, Arch in `bin`.
pub struct SystemUfw;

const PLACES: [&str; 2] = ["/usr/sbin/ufw", "/usr/bin/ufw"];

/// How long one command of ufw has: the unit that runs this gives the whole request a minute.
const DEADLINE: Duration = Duration::from_secs(20);
/// The most that is read of each output of a command.
const MOST_OUTPUT: usize = 1_048_576;

/// Runs `program` with these arguments, bounded in time and in what it may print
/// (`sysdeck_backup_proc`): this process is root.
pub fn run_tool(program: &Path, args: &[String], deadline: Duration) -> Result<String, String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C.UTF-8");
    let said = run_said(&mut command, None, deadline, MOST_OUTPUT).map_err(|stopped| {
        match stopped {
            Stopped::Spawn => "ufw could not be run",
            Stopped::TimedOut => "ufw took too long and was given up on",
            Stopped::TooMuch => "ufw printed more than is read",
        }
        .to_owned()
    })?;
    if said.success {
        return Ok(String::from_utf8_lossy(&said.stdout).into_owned());
    }
    let both = [said.stderr, said.stdout].concat();
    Err(String::from_utf8_lossy(&both).into_owned())
}

impl Ufw for SystemUfw {
    fn run(&self, args: &[String]) -> Result<String, String> {
        let program = PLACES
            .iter()
            .find(|p| Path::new(p).is_file())
            .ok_or("ufw is not installed")?;
        run_tool(Path::new(program), args, DEADLINE)
    }
}

fn list(ufw: &impl Ufw) -> Reply {
    let args = ["show", "added"].map(str::to_owned);
    ufw.run(&args).map(|output| parse_added(&output))
}

/// Does what was asked and says what the rules are afterwards.
pub fn answer(ufw: &impl Ufw, request: &Request) -> Reply {
    match request {
        Request::List => list(ufw),
        Request::Add(rule) => {
            ufw.run(&rule.args())?;
            list(ufw)
        }
        Request::Delete(rule) => {
            // Only a rule that is there now, so the words given to ufw are its own.
            if !list(ufw)?.contains(rule) {
                return Err("that rule is not there any more".to_owned());
            }
            let args = delete_args(rule).ok_or("that rule cannot be deleted from here")?;
            ufw.run(&args)?;
            list(ufw)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use sysdeck_core::ufw::NewRule;

    use super::*;

    /// Lists one rule and remembers every command.
    #[derive(Default)]
    struct Fake(RefCell<Vec<String>>);

    impl Ufw for Fake {
        fn run(&self, args: &[String]) -> Result<String, String> {
            self.0.borrow_mut().push(args.join(" "));
            Ok("Added user rules:\nufw allow 22/tcp\n".to_owned())
        }
    }

    #[test]
    fn adding_runs_ufw_and_then_lists() {
        let ufw = Fake::default();
        let rule = NewRule::parse("allow", "in", "80", "tcp", "").unwrap();
        let reply = answer(&ufw, &Request::Add(rule));
        assert_eq!(reply, Ok(vec!["allow 22/tcp".to_owned()]));
        assert_eq!(
            *ufw.0.borrow(),
            ["allow in proto tcp from any to any port 80", "show added"]
        );
    }

    #[test]
    fn only_a_rule_that_is_there_is_deleted() {
        let ufw = Fake::default();
        assert!(answer(&ufw, &Request::Delete("allow 80/tcp".into())).is_err());
        assert_eq!(*ufw.0.borrow(), ["show added"]);
        answer(&ufw, &Request::Delete("allow 22/tcp".into())).unwrap();
        assert_eq!(ufw.0.borrow()[2], "delete allow 22/tcp");
    }
}
