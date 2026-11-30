pub use sysdeck_panel::Load;

/// Why the rules could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesFailure {
    /// Polkit wants the user to authenticate first (`a` does that).
    AuthenticationRequired,
    /// Polkit refused: not authorized, or the user cancelled the password prompt.
    Denied,
    /// `sysdeckd` is not installed or cannot be started.
    Unavailable,
    Other(String),
}
