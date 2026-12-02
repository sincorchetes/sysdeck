//! The unit files the Services panel can make: a service or a timer for the user's own systemd.
//!
//! What is typed in a form is untrusted until it has passed through here: a unit file is a list
//! of lines, so a value with a line break could add a directive of its own, and every value is
//! kept to one line of plain characters. Nothing here touches the disk or the bus.

use std::fmt;

const MAX_NAME: usize = 64;
const MAX_COMMAND: usize = 1024;
const MAX_TEXT: usize = 200;
const MAX_WHEN: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A program that keeps running.
    Simple,
    /// A program that does a job and ends.
    Oneshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    No,
    OnFailure,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSpec {
    /// The name without `.service`.
    pub name: String,
    pub description: String,
    /// The program, by its full path, and its arguments.
    pub command: String,
    pub kind: Kind,
    pub restart: Restart,
    /// Empty leaves it to systemd.
    pub working_dir: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    /// `OnCalendar=`: `daily`, `Mon *-*-* 08:00`...
    Calendar(String),
    /// `OnBootSec=`: a time after the machine started (`15min`).
    AfterBoot(String),
    /// `OnUnitActiveSec=`: a time after it last ran (`1h`).
    Every(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerSpec {
    /// The name without `.timer`.
    pub name: String,
    /// The service it starts; empty means the one with the same name.
    pub activates: String,
    pub when: When,
    /// Run at once what was missed while the machine was off (calendar timers only).
    pub persistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecError {
    Name,
    Description,
    Command,
    WorkingDir,
    Activates,
    When,
}

impl fmt::Display for SpecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Name => "a name is 1 to 64 letters, digits, - _ . or @",
            Self::Description => "the description is one line, up to 200 characters",
            Self::Command => "the command starts with the full path of a program",
            Self::WorkingDir => "the working directory is a full path",
            Self::Activates => "the service to start is a name like backup.service",
            Self::When => "that is not a time: use words like daily, or 15min",
        })
    }
}

impl std::error::Error for SpecError {}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
}

/// One line of printable text, so that it cannot start another line of the file.
fn is_line(text: &str, most: usize) -> bool {
    text.len() <= most && !text.chars().any(char::is_control)
}

fn is_full_path(text: &str) -> bool {
    text.starts_with('/') && !text.contains("..") && is_line(text, MAX_COMMAND)
}

fn is_calendar(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || " :*,./~+-".contains(c);
    !text.trim().is_empty() && text.len() <= MAX_WHEN && text.chars().all(plain)
}

fn is_span(text: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == ' ' || c == '.';
    text.chars().next().is_some_and(|c| c.is_ascii_digit())
        && text.len() <= 40
        && text.chars().all(plain)
}

impl ServiceSpec {
    pub fn file_name(&self) -> String {
        format!("{}.service", self.name)
    }

    pub fn check(&self) -> Result<(), SpecError> {
        if !is_name(&self.name) {
            return Err(SpecError::Name);
        }
        if !is_line(&self.description, MAX_TEXT) {
            return Err(SpecError::Description);
        }
        let program = self.command.split_whitespace().next().unwrap_or("");
        if !is_full_path(program) || !is_line(&self.command, MAX_COMMAND) {
            return Err(SpecError::Command);
        }
        if !self.working_dir.is_empty() && !is_full_path(&self.working_dir) {
            return Err(SpecError::WorkingDir);
        }
        Ok(())
    }

    /// The text of the file, for the user's own manager (`default.target`).
    pub fn render(&self) -> String {
        let kind = match self.kind {
            Kind::Simple => "simple",
            Kind::Oneshot => "oneshot",
        };
        let restart = match self.restart {
            Restart::No => "no",
            Restart::OnFailure => "on-failure",
            Restart::Always => "always",
        };
        let mut text = format!(
            "[Unit]\nDescription={}\n\n[Service]\nType={kind}\nExecStart={}\n",
            self.description, self.command
        );
        if self.kind == Kind::Simple {
            text.push_str(&format!("Restart={restart}\n"));
        }
        if !self.working_dir.is_empty() {
            text.push_str(&format!("WorkingDirectory={}\n", self.working_dir));
        }
        text.push_str("\n[Install]\nWantedBy=default.target\n");
        text
    }
}

impl TimerSpec {
    pub fn file_name(&self) -> String {
        format!("{}.timer", self.name)
    }

    /// The service the timer starts.
    pub fn service(&self) -> String {
        if self.activates.is_empty() {
            format!("{}.service", self.name)
        } else {
            self.activates.clone()
        }
    }

    pub fn check(&self) -> Result<(), SpecError> {
        if !is_name(&self.name) {
            return Err(SpecError::Name);
        }
        let service = self.service();
        let named = service.strip_suffix(".service").is_some_and(is_name);
        if !named {
            return Err(SpecError::Activates);
        }
        let good = match &self.when {
            When::Calendar(text) => is_calendar(text),
            When::AfterBoot(text) | When::Every(text) => is_span(text),
        };
        good.then_some(()).ok_or(SpecError::When)
    }

    pub fn render(&self) -> String {
        let (key, value) = match &self.when {
            When::Calendar(text) => ("OnCalendar", text),
            When::AfterBoot(text) => ("OnBootSec", text),
            When::Every(text) => ("OnUnitActiveSec", text),
        };
        let mut text = format!(
            "[Unit]\nDescription=Timer for {}\n\n[Timer]\n{key}={}\n",
            self.service(),
            value.trim()
        );
        // An `Every` timer counts from the last run, so it needs a first one: at boot.
        if matches!(self.when, When::Every(_)) {
            text.push_str("OnBootSec=1min\n");
        }
        if self.persistent && matches!(self.when, When::Calendar(_)) {
            text.push_str("Persistent=true\n");
        }
        text.push_str(&format!(
            "Unit={}\n\n[Install]\nWantedBy=timers.target\n",
            self.service()
        ));
        text
    }
}

/// A unit file to make.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewUnit {
    Service(ServiceSpec),
    Timer(TimerSpec),
}

impl NewUnit {
    pub fn check(&self) -> Result<(), SpecError> {
        match self {
            Self::Service(spec) => spec.check(),
            Self::Timer(spec) => spec.check(),
        }
    }

    pub fn file_name(&self) -> String {
        match self {
            Self::Service(spec) => spec.file_name(),
            Self::Timer(spec) => spec.file_name(),
        }
    }

    pub fn render(&self) -> String {
        match self {
            Self::Service(spec) => spec.render(),
            Self::Timer(spec) => spec.render(),
        }
    }
}

#[cfg(test)]
mod tests;
