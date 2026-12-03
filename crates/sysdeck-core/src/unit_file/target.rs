/// Where a service hangs in the user's manager: the target that pulls it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// `default.target`: when the user's manager starts (at login).
    #[default]
    Default,
    /// `graphical-session.target`: when a graphical session is up.
    GraphicalSession,
    /// No `[Install]` section: it only runs when started by hand or by another unit.
    Manual,
}

impl Target {
    /// The unit the service is wanted by, if it is wanted by any.
    pub fn unit(self) -> Option<&'static str> {
        match self {
            Self::Default => Some("default.target"),
            Self::GraphicalSession => Some("graphical-session.target"),
            Self::Manual => None,
        }
    }
}
