//! What has been typed, and what is said under it. No screen and no PAM.

use sysdeck_pam::Secret;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Asking,
    Checking,
    Wrong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key<'a> {
    Text(&'a str),
    Erase,
    Clear,
    Enter,
}

#[derive(Default)]
pub struct Prompt {
    typed: Secret,
    status: Status,
}

impl Prompt {
    pub fn status(&self) -> Status {
        self.status
    }

    /// How many characters have been typed, to draw one mark for each.
    pub fn length(&self) -> usize {
        // Every byte that does not continue a character starts one.
        let bytes = self.typed.as_bytes().iter();
        bytes
            .filter(|&&byte| byte & 0b1100_0000 != 0b1000_0000)
            .count()
    }

    /// Takes a key. Gives the password back when it is to be checked.
    pub fn press(&mut self, key: Key<'_>) -> Option<Secret> {
        match key {
            Key::Text(text) => {
                if !text.chars().any(char::is_control) {
                    // Past the longest password the key does nothing.
                    let _ = self.typed.extend(text.as_bytes());
                    self.status = Status::Asking;
                }
            }
            Key::Erase => self.erase(),
            Key::Clear => self.typed.clear(),
            Key::Enter if !self.typed.is_empty() => {
                self.status = Status::Checking;
                return Some(std::mem::take(&mut self.typed));
            }
            Key::Enter => {}
        }
        None
    }

    /// The password was not accepted.
    pub fn refused(&mut self) {
        self.status = Status::Wrong;
    }

    fn erase(&mut self) {
        let bytes = self.typed.as_bytes();
        let start = bytes
            .iter()
            .rposition(|&byte| byte & 0b1100_0000 != 0b1000_0000);
        self.typed.truncate(start.unwrap_or(0));
    }
}

#[cfg(test)]
mod tests;
