//! What the pass decided, as the line that says it.

use sysdeck_backup_guest::Reply;

use crate::pass::Verdict;

impl From<&Verdict> for Reply {
    fn from(verdict: &Verdict) -> Self {
        match verdict {
            Verdict::Ready { frozen } => Self::Ready(*frozen),
            Verdict::Nothing => Self::Nothing,
            Verdict::Abort(why) => Self::Abort(why.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use sysdeck_backup_guest::Why;
    use sysdeck_libvirt::{DomainUuid, sample_uuid};

    use super::*;

    #[test]
    fn a_verdict_becomes_its_reply() {
        assert_eq!(Reply::from(&Verdict::Ready { frozen: 4 }), Reply::Ready(4));
        assert_eq!(Reply::from(&Verdict::Nothing), Reply::Nothing);
        let why = vec![(DomainUuid::parse(&sample_uuid(2)).unwrap(), Why::Failed)];
        assert_eq!(Reply::from(&Verdict::Abort(why.clone())), Reply::Abort(why));
    }
}
