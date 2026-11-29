pub use sysdeck_panel::Load;

/// Why the rules could not be read, in terms the user can act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesFailure {
    /// The service refused: the user is not allowed to read the rules.
    Denied,
    /// `sysdeckd` is not installed or cannot be started.
    Unavailable,
    Other(String),
}
