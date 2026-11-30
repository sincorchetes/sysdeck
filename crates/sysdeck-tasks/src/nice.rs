//! What the process view needs to change a niceness: which process, how, and what
//! came of it.

use sysdeck_core::host::priority::{self, Nice, PriorityError};

use crate::signals::Target;

/// Changes nicenesses. The program uses the kernel; the tests use a fake.
pub trait NiceSetter: Send {
    fn set(&self, target: &Target, nice: Nice) -> Result<(), PriorityError>;
}

/// Through the kernel, for the processes the user may change.
pub struct KernelNice;

impl NiceSetter for KernelNice {
    fn set(&self, target: &Target, nice: Nice) -> Result<(), PriorityError> {
        priority::set_nice(target.pid, target.start_ticks, nice)
    }
}

/// What came of the last change, shown above the table until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NiceOutcome {
    pub target: Target,
    pub nice: Nice,
    pub result: Result<(), PriorityError>,
}
