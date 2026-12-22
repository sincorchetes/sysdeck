use std::fmt;

use sysdeck_libvirt::DomainUuid;

use crate::{MAX_DISKS, MAX_DOMAINS};

/// Why there is no plan: the input is not one that was made by the code that should make it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    TooManyDomains,
    /// A machine twice in the profile.
    DuplicateWanted(DomainUuid),
    /// A machine twice in what was seen: two reads of one machine are not one.
    DuplicateSeen(DomainUuid),
    TooManyDisks(DomainUuid),
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyDomains => write!(f, "more than {MAX_DOMAINS} machines"),
            Self::DuplicateWanted(_) => f.write_str("a machine is twice in the profile"),
            Self::DuplicateSeen(_) => f.write_str("a machine was read twice"),
            Self::TooManyDisks(_) => write!(f, "a machine with more than {MAX_DISKS} disks"),
        }
    }
}

impl std::error::Error for PlanError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_says_what_it_is_and_names_no_machine() {
        let uuid = DomainUuid::from_bytes([7; 16]).unwrap_or_else(|_| unreachable!());
        let said: Vec<String> = [
            PlanError::TooManyDomains,
            PlanError::DuplicateWanted(uuid),
            PlanError::DuplicateSeen(uuid),
            PlanError::TooManyDisks(uuid),
        ]
        .iter()
        .map(ToString::to_string)
        .collect();
        assert!(said[0].contains(&MAX_DOMAINS.to_string()));
        assert!(said[3].contains(&MAX_DISKS.to_string()));
        let mut distinct = said.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), said.len());
        assert!(said.iter().all(|text| !text.contains("0707")));
    }
}
