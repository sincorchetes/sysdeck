use super::*;

fn monitor(name: &str, status: Status) -> Monitor {
    Monitor {
        name: name.to_owned(),
        status,
    }
}

#[test]
fn each_answer_has_its_own_exit_code_and_says_what_to_do() {
    let (no_session, code) = describe(None);
    assert_eq!(code, 2);
    assert!(no_session.contains("no session"));
    let (not_asked, code) = describe(Some(Report::NotAsked));
    assert_eq!(code, 1);
    assert!(not_asked.contains("SYSDECK_WM_HDR=1"));
    assert!(not_asked.contains("programs.sysdeck.wm.hdr.enable"));
    let (unreadable, code) = describe(Some(Report::Unreadable));
    assert_eq!(code, 3);
    assert!(unreadable.contains("not what the compositor writes"));
    let (none, code) = describe(Some(Report::Monitors(vec![])));
    assert_eq!((none.as_str(), code), ("No monitor is lit.\n", 0));
}

#[test]
fn a_line_for_each_monitor_in_the_order_it_was_told() {
    let (text, code) = describe(Some(Report::Monitors(vec![
        monitor("HDMI-A-1", Status::Hdr),
        monitor("eDP-1", Status::Sdr),
        monitor("DP-2", Status::Refused(Reason::Modeset)),
        monitor("DP-3", Status::Refused(Reason::Test)),
    ])));
    assert_eq!(code, 0);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines.first(),
        Some(&"HDMI-A-1: HDR10 (PQ, BT.2020, ten bits)")
    );
    assert_eq!(lines.get(1), Some(&"eDP-1: SDR"));
    assert!(lines.get(2).is_some_and(|line| line.starts_with("DP-2: SDR, HDR was refused (the modeset failed)")));
    assert!(lines.get(3).is_some_and(|line| {
        line.starts_with("DP-3: SDR, HDR was refused (the test of the commit failed")
    }));
}
