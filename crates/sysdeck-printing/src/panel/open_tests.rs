//! What opening the panel starts: one reader that follows the service, or the two clocks.

use sysdeck_ipp::Client;

use super::*;
use crate::{backend::Ipp, fixtures::Fake, queue::Queue};

struct Nothing;

impl Queue for Nothing {
    fn jobs(&self) -> Result<Vec<sysdeck_ipp::Job>, Failure> {
        Err(Failure::ServiceMissing)
    }

    fn act(&self, _: Action, _: &sysdeck_ipp::Job) -> Result<(), Failure> {
        Err(Failure::ServiceMissing)
    }

    fn printers(&self) -> Result<Printers, Failure> {
        Err(Failure::ServiceMissing)
    }
}

#[test]
fn with_a_service_one_job_follows_it_and_without_one_the_printers_and_the_queue_have_clocks() {
    let with = Ipp::new(Client::at("/nonexistent/sysdeck/cups.sock")).with_queue(Arc::new(Nothing));
    let mut panel = PrintingPanel::new(Arc::new(with), || 0);
    assert_eq!(panel.on_open().len(), 1);
    let mut panel_without = PrintingPanel::new(Arc::new(Fake::with_jobs(vec![])), || 0);
    assert_eq!(panel_without.on_open().len(), 2);
}
