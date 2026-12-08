//! User-defined and pinned favorite applications stored in `config.toml`, plus pure XDG `Exec=`
//! argv tokenization and shell-safe single-quoting for `Terminal=true` command handoff.
//!
//! `config.toml` is untrusted: every desktop ID, app name, program token, and argument is checked
//! and bounded here before being kept or passed to `StartTransientUnit`.

use serde::{Deserialize, Serialize};

pub const MAX_FAVORITES: usize = 32;
pub const MAX_PINNED: usize = 64;
pub const MAX_NAME: usize = 48;
pub const MAX_DESKTOP_ID: usize = 96;
pub const MAX_TOKEN: usize = 256;
pub const MAX_ARGS: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoriteApp {
    pub name: String,
    pub program: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default)]
    pub terminal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppError {
    Name,
    Program,
    Args,
    UnclosedQuote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveAppError {
    Invalid(AppError),
    Taken,
    Full,
}

pub fn valid_desktop_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_DESKTOP_ID
        && !id.contains("..")
        && id.ends_with(".desktop")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name == name.trim()
        && !name.chars().any(char::is_control)
}

/// A program is either an absolute path (`/usr/bin/firefox`, no `..` component and no control
/// bytes) or a bare executable name (`firefox`, `[A-Za-z0-9._+-]+`, no `/` and not `.` or `..`).
pub fn valid_program(prog: &str) -> bool {
    if prog.is_empty() || prog.len() > MAX_TOKEN || prog.chars().any(char::is_control) {
        return false;
    }
    if prog.starts_with('/') {
        !prog.ends_with('/')
            && !std::path::Path::new(prog)
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
    } else {
        !matches!(prog, "." | "..")
            && prog
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
    }
}

pub fn valid_arg(arg: &str) -> bool {
    !arg.is_empty() && arg.len() <= MAX_TOKEN && !arg.chars().any(char::is_control)
}

impl FavoriteApp {
    pub fn check(&self) -> Result<(), AppError> {
        if !valid_name(&self.name) {
            return Err(AppError::Name);
        }
        if !valid_program(&self.program) {
            return Err(AppError::Program);
        }
        if self.args.len() > MAX_ARGS || !self.args.iter().all(|a| valid_arg(a)) {
            return Err(AppError::Args);
        }
        Ok(())
    }

    pub fn command_display(&self) -> String {
        let mut parts = vec![self.program.clone()];
        for a in &self.args {
            if a.chars().any(char::is_whitespace) {
                parts.push(format!("\"{a}\""));
            } else {
                parts.push(a.clone());
            }
        }
        parts.join(" ")
    }
}

pub fn sanitized_favorites(apps: Vec<FavoriteApp>) -> Vec<FavoriteApp> {
    let mut kept: Vec<FavoriteApp> = Vec::new();
    for app in apps {
        if app.check().is_ok() && !kept.iter().any(|a| a.name == app.name) {
            kept.push(app);
        }
    }
    kept.truncate(MAX_FAVORITES);
    kept
}

pub fn sanitized_pinned(mut ids: Vec<String>) -> Vec<String> {
    ids.retain(|id| valid_desktop_id(id));
    ids.sort();
    ids.dedup();
    ids.truncate(MAX_PINNED);
    ids
}

pub fn can_save(
    existing: &[FavoriteApp],
    replacing: Option<&str>,
    app: &FavoriteApp,
) -> Result<(), SaveAppError> {
    app.check().map_err(SaveAppError::Invalid)?;
    let taken = existing
        .iter()
        .any(|a| a.name == app.name && Some(a.name.as_str()) != replacing);
    if taken {
        return Err(SaveAppError::Taken);
    }
    if replacing.is_none() && existing.len() >= MAX_FAVORITES {
        return Err(SaveAppError::Full);
    }
    Ok(())
}

/// Splits an XDG Desktop Entry `Exec=` or user-entered command line into `(program, args)` without
/// invoking a shell: handles single/double quotes and backslash escapes, drops `%f`/`%u`/`%i`...
/// field codes (`%%` becomes `%`), and validates every token.
pub fn parse_exec_line(line: &str) -> Result<(String, Vec<String>), AppError> {
    if line.chars().any(char::is_control) {
        return Err(AppError::Program);
    }
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') if c == '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                }
            }
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                in_token = true;
                quote = Some(c);
            }
            None if c == '\\' => {
                if let Some(next) = chars.next() {
                    in_token = true;
                    cur.push(next);
                }
            }
            None if c.is_ascii_whitespace() => {
                if in_token {
                    push_expanded_token(&mut tokens, &cur);
                    cur.clear();
                    in_token = false;
                }
            }
            None => {
                in_token = true;
                cur.push(c);
            }
        }
    }
    if quote.is_some() {
        return Err(AppError::UnclosedQuote);
    }
    if in_token {
        push_expanded_token(&mut tokens, &cur);
    }
    let mut iter = tokens.into_iter();
    let program = iter.next().ok_or(AppError::Program)?;
    if !valid_program(&program) {
        return Err(AppError::Program);
    }
    let args: Vec<String> = iter.collect();
    if args.len() > MAX_ARGS || !args.iter().all(|a| valid_arg(a)) {
        return Err(AppError::Args);
    }
    Ok((program, args))
}

fn push_expanded_token(out: &mut Vec<String>, raw: &str) {
    if raw.len() == 2 && raw.starts_with('%') && raw != "%%" {
        return;
    }
    let mut expanded = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if chars.peek() == Some(&'%') {
                chars.next();
                expanded.push('%');
            } else {
                let _ = chars.next();
            }
        } else {
            expanded.push(c);
        }
    }
    if !expanded.is_empty() {
        out.push(expanded);
    }
}

/// Formats `(program, args)` as a single-line POSIX command safe to write into a Terminal tab
/// without pressing Enter: simple `[A-Za-z0-9._/+=-]+` tokens stay bare and everything else is
/// single-quoted (`'` -> `'\''`), refusing any control character.
pub fn format_terminal_command(program: &str, args: &[String]) -> Result<String, AppError> {
    if !valid_program(program) {
        return Err(AppError::Program);
    }
    if args.len() > MAX_ARGS || !args.iter().all(|a| valid_arg(a)) {
        return Err(AppError::Args);
    }
    let quote_one = |tok: &str| -> String {
        if tok.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | '=' | ':')
        }) {
            tok.to_owned()
        } else {
            format!("'{}'", tok.replace('\'', "'\\''"))
        }
    };
    let mut out = quote_one(program);
    for a in args {
        out.push(' ');
        out.push_str(&quote_one(a));
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
