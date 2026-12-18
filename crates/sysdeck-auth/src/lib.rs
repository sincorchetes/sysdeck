//! The polkit authentication agent of the terminal dashboard.
//!
//! When `sysdeckd` (or systemd) needs a password, polkit calls the agent that is
//! registered for the caller's session. This crate is that agent, without any
//! screen: it serves `org.freedesktop.PolicyKit1.AuthenticationAgent`, talks to
//! polkit's own helper to check the password with PAM, and reports what it needs from
//! the user as [`Ask`] values on a channel. The shell turns them into a prompt.
//!
//! The helper is reached through the socket `polkit-agent-helper.socket` when systemd
//! provides it, and by spawning `polkit-agent-helper-1` otherwise (see `AGENTS.md`).
//! The helper tells polkit about the result itself, so the agent never needs
//! privileges.

mod agent;
mod caller;
mod connect;
mod identity;
mod line;
pub mod prompt;
mod register;
mod serve;
mod session;

pub use agent::{AGENT_PATH, Agent, AgentError, Ask, Challenge, MAX_ATTEMPTS};
pub use connect::{HELPER_SOCKET, SystemHelper};
pub use line::Event;
pub use register::{RegisterError, register, register_session, unregister};
pub use serve::{polkit_locale, serve, serve_session};
pub use session::Session;
