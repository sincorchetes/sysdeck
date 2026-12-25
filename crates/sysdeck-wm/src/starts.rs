//! The keys of a keyboard that start a program: the calculator, the files, the mail and the
//! home page. They have a default and `wm.conf` can say another (`bind XF86Mail exec ...`), or
//! turn it off (`unbind XF86Mail`). Behind the lock they do nothing.

use sysdeck_compositor::input::keyboard::Keysym;

/// What a key starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Starts {
    Calculator,
    Files,
    /// The program the user chose for the mail.
    Mail,
    /// The program the user chose for the web.
    Web,
}

impl Starts {
    /// What the key starts, if it is one of these.
    pub fn of_key(key: Keysym) -> Option<Self> {
        match key {
            Keysym::XF86_Calculator => Some(Self::Calculator),
            Keysym::XF86_Explorer => Some(Self::Files),
            Keysym::XF86_Mail => Some(Self::Mail),
            Keysym::XF86_HomePage | Keysym::XF86_WWW => Some(Self::Web),
            _ => None,
        }
    }

    /// The program and what it is started with. All are ours and take nothing from outside:
    /// the program for the mail or the web is looked for by `sysdeck`, not by the compositor.
    pub fn command(self) -> (&'static str, [&'static str; 2]) {
        match self {
            Self::Calculator => ("sysdeck-window", ["--panel", "calc"]),
            Self::Files => ("sysdeck-window", ["--panel", "files"]),
            Self::Mail => ("sysdeck", ["--open", "mail"]),
            Self::Web => ("sysdeck", ["--open", "web"]),
        }
    }
}

#[cfg(test)]
mod tests;
