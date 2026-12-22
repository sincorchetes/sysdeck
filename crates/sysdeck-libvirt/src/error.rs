//! What can go wrong with a call, the same in every transport. A refusal and a malformed reply
//! look the same through libvirt-dbus and through the RPC client: that is the contract.

use crate::text::SafeText;
use std::fmt;

/// Why there is no libvirt to talk to; the panel shows one translated message for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// Nobody owns `org.libvirt` and the program is not there.
    NotInstalled,
    /// The service exists and does not answer.
    NotRunning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HvError {
    Unavailable(Unavailable),
    /// The uuid names no domain (it was undefined since it was listed).
    NotFound,
    /// polkit or libvirt's own access control said no.
    Denied,
    /// libvirt is there and did not answer in time: busy, not gone. A change that timed out may
    /// or may not have happened, so it is never sent again by itself.
    TimedOut,
    /// This transport does not offer the call; a capability, never a silent difference.
    Unsupported(&'static str),
    /// The reply is not what the contract allows. Never a panic.
    Malformed(&'static str),
    TooMany {
        what: &'static str,
        limit: usize,
    },
    TooLarge {
        what: &'static str,
        limit: usize,
    },
    /// libvirt refused or failed; its text is untrusted and sanitized.
    Failed(SafeText),
    /// The guest cannot be frozen or thawed: see [`GuestFault`].
    Guest(GuestFault),
    /// The machine is not what the user saw when they chose the action: nothing was sent.
    Stale(Stale),
}

/// Why a guest cannot be frozen (or thawed): the machine is not running, or its agent does not answer.
/// A frozen guest has to be thawed even then, so the two are told apart from a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestFault {
    /// There is no guest in memory to freeze.
    NotRunning,
    /// The agent inside the guest is missing or does not answer.
    AgentUnavailable,
}

impl GuestFault {
    pub fn key(self) -> &'static str {
        match self {
            Self::NotRunning => "guest_not_running",
            Self::AgentUnavailable => "guest_agent_unavailable",
        }
    }
}

/// How a pinned machine differs from what was confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stale {
    /// The action does not make sense in the state the user saw.
    NotAllowed,
    /// The machine is in another state now.
    State,
    /// Its definition was changed (by somebody else) after the user saw it.
    Xml,
}

impl Stale {
    pub fn key(self) -> &'static str {
        match self {
            Self::NotAllowed => "stale_not_allowed",
            Self::State => "stale_state",
            Self::Xml => "stale_xml",
        }
    }
}

impl HvError {
    /// libvirt failed and said something: its text is untrusted, sanitized and cut.
    pub fn failed(text: &str) -> Self {
        Self::Failed(SafeText::new(text, crate::limits::MAX_TEXT_CHARS))
    }

    /// The key of the translated message of the panel.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Unavailable(Unavailable::NotInstalled) => "not_installed",
            Self::Unavailable(Unavailable::NotRunning) => "not_running",
            Self::NotFound => "not_found",
            Self::Denied => "denied",
            Self::TimedOut => "timed_out",
            Self::Unsupported(_) => "unsupported",
            Self::Malformed(_) => "malformed",
            Self::TooMany { .. } => "too_many",
            Self::TooLarge { .. } => "too_large",
            Self::Failed(_) => "failed",
            Self::Guest(fault) => fault.key(),
            Self::Stale(stale) => stale.key(),
        }
    }
}

impl fmt::Display for HvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(Unavailable::NotInstalled) => f.write_str("libvirt is not installed"),
            Self::Unavailable(Unavailable::NotRunning) => f.write_str("libvirt is not running"),
            Self::NotFound => f.write_str("the machine no longer exists"),
            Self::Denied => f.write_str("not allowed"),
            Self::TimedOut => f.write_str("libvirt did not answer in time"),
            Self::Unsupported(what) => write!(f, "not available through this transport: {what}"),
            Self::Malformed(what) => write!(f, "malformed reply: {what}"),
            Self::TooMany { what, limit } => write!(f, "more than {limit} {what}"),
            Self::TooLarge { what, limit } => write!(f, "{what} is larger than {limit} bytes"),
            Self::Failed(text) => write!(f, "libvirt: {text}"),
            Self::Guest(GuestFault::NotRunning) => f.write_str("the machine is not running"),
            Self::Guest(GuestFault::AgentUnavailable) => {
                f.write_str("the agent of the guest does not answer")
            }
            Self::Stale(Stale::NotAllowed) => f.write_str("not possible in that state"),
            Self::Stale(Stale::State) => f.write_str("the machine is in another state now"),
            Self::Stale(Stale::Xml) => f.write_str("the machine was changed since it was shown"),
        }
    }
}

impl std::error::Error for HvError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_its_own_key() {
        let all = [
            HvError::Unavailable(Unavailable::NotInstalled),
            HvError::Unavailable(Unavailable::NotRunning),
            HvError::NotFound,
            HvError::Denied,
            HvError::TimedOut,
            HvError::Unsupported("console"),
            HvError::Malformed("x"),
            HvError::TooMany {
                what: "d",
                limit: 1,
            },
            HvError::TooLarge {
                what: "x",
                limit: 1,
            },
            HvError::Failed(SafeText::new("boom", 8)),
            HvError::Guest(GuestFault::NotRunning),
            HvError::Guest(GuestFault::AgentUnavailable),
            HvError::Stale(Stale::NotAllowed),
            HvError::Stale(Stale::State),
            HvError::Stale(Stale::Xml),
        ];
        let mut keys: Vec<&str> = all.iter().map(HvError::key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }

    #[test]
    fn a_failure_text_is_sanitized_and_cut() {
        let HvError::Failed(text) = HvError::failed("a\u{1b}b") else {
            unreachable!("failed() makes a Failed")
        };
        assert_eq!(text.as_str(), "a\u{FFFD}b");
        let long = "x".repeat(crate::limits::MAX_TEXT_CHARS + 5);
        let HvError::Failed(text) = HvError::failed(&long) else {
            unreachable!("failed() makes a Failed")
        };
        assert_eq!(text.as_str().chars().count(), crate::limits::MAX_TEXT_CHARS);
    }

    #[test]
    fn messages_name_the_limit_and_the_reason() {
        assert_eq!(
            HvError::TooMany {
                what: "domains",
                limit: 500
            }
            .to_string(),
            "more than 500 domains"
        );
        assert_eq!(
            HvError::TooLarge {
                what: "the XML",
                limit: 7
            }
            .to_string(),
            "the XML is larger than 7 bytes"
        );
        assert!(
            HvError::Unsupported("console")
                .to_string()
                .contains("console")
        );
        assert!(HvError::Malformed("state").to_string().contains("state"));
        assert!(
            HvError::Failed(SafeText::new("boom", 8))
                .to_string()
                .contains("boom")
        );
        assert_ne!(
            HvError::Unavailable(Unavailable::NotInstalled).to_string(),
            HvError::Unavailable(Unavailable::NotRunning).to_string()
        );
        let stale: Vec<String> = [Stale::NotAllowed, Stale::State, Stale::Xml]
            .map(|s| HvError::Stale(s).to_string())
            .into();
        assert_eq!(
            stale.iter().collect::<std::collections::HashSet<_>>().len(),
            3
        );
        let not_running = HvError::Guest(GuestFault::NotRunning).to_string();
        let no_agent = HvError::Guest(GuestFault::AgentUnavailable).to_string();
        assert_ne!(not_running, no_agent);
        assert!(no_agent.contains("agent"));
        assert!(!HvError::NotFound.to_string().is_empty());
        assert!(!HvError::Denied.to_string().is_empty());
    }
}
