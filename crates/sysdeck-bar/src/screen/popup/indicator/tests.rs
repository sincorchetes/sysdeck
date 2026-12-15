use std::{cell::RefCell, time::Duration};

use sysdeck_core::bar_indicators::Indicator;

use super::{Fetched, fetch_menu};

const PAUSE: Duration = Duration::from_millis(1);

/// Runs `fetch_menu` and says what happened, in order: `read`, `scan`, `send`.
fn run(which: Indicator, scan_result: bool) -> Vec<&'static str> {
    let log = RefCell::new(Vec::new());
    fetch_menu(
        which,
        |_| {
            log.borrow_mut().push("read");
            None
        },
        || {
            log.borrow_mut().push("scan");
            scan_result
        },
        PAUSE,
        |fetched| {
            let Fetched::Indicator { which: sent, menu } = fetched else {
                panic!("an indicator menu was expected");
            };
            assert_eq!(sent, which);
            assert!(menu.is_none());
            log.borrow_mut().push("send");
        },
    );
    log.into_inner()
}

#[test]
fn an_indicator_that_does_not_scan_sends_once_and_never_scans() {
    assert_eq!(run(Indicator::Sound, true), ["read", "send"]);
}

#[test]
fn wifi_reads_again_after_a_scan_that_started() {
    assert_eq!(
        run(Indicator::Wifi, true),
        ["read", "send", "scan", "read", "send"]
    );
}

#[test]
fn wifi_sends_once_when_the_scan_did_not_start() {
    assert_eq!(run(Indicator::Wifi, false), ["read", "send", "scan"]);
}
