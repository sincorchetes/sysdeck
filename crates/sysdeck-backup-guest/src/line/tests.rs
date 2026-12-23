#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use sysdeck_libvirt::sample_uuid;

use super::*;

const RUN: &str = "00000000000000ab";

#[test]
fn a_freeze_names_a_run_and_a_source() {
    let command = parse_command(&format!("freeze {RUN} vg0/vms")).unwrap();
    assert_eq!(
        command,
        Command::Freeze {
            run: RunId::new(0xab),
            source: Source::parse("vg0/vms").unwrap(),
        }
    );
    let zfs = parse_command(&format!("freeze {RUN} zfs:tank/vms")).unwrap();
    assert!(matches!(
        zfs,
        Command::Freeze {
            source: Source::Zfs(_),
            ..
        }
    ));
}

#[test]
fn a_thaw_is_the_word_and_nothing_else() {
    assert_eq!(parse_command("thaw"), Ok(Command::Thaw));
    for line in ["thaw ", "thaw now", " thaw", "THAW", "thaw\t"] {
        assert_eq!(parse_command(line), Err(Bad), "{line:?}");
    }
}

#[test]
fn what_is_not_a_command_is_refused() {
    let long = format!("freeze {RUN} vg0/{}", "a".repeat(MAX_LINE));
    let lines = [
        "",
        "freeze",
        "freeze vg0/vms",
        &format!("freeze  {RUN} vg0/vms"),
        &format!("freeze {RUN} vg0/vms "),
        &format!("freeze {RUN} vg0/vms extra"),
        &format!("freeze {} vg0/vms", RUN.to_uppercase()),
        "freeze 1 vg0/vms",
        &format!("freeze {RUN} nonsense"),
        &format!("freeze {RUN} vg0/../etc"),
        &format!("Freeze {RUN} vg0/vms"),
        &format!("freeze {RUN} vg0/vms\r"),
        &format!("freeze {RUN} vg0/vm\u{0}s"),
        &format!("freeze {RUN} vg0/vmé"),
        &long,
    ];
    for line in lines {
        assert_eq!(parse_command(line), Err(Bad), "{line:?}");
    }
}

fn uuid(index: usize) -> DomainUuid {
    DomainUuid::parse(&sample_uuid(index)).unwrap()
}

#[test]
fn every_reply_has_its_line() {
    let lines = [
        (Reply::Ready(2), "ready 2"),
        (Reply::Nothing, "nothing"),
        (Reply::Busy, "busy"),
        (Reply::Unavailable, "unavailable"),
        (Reply::Thawed, "thawed"),
        (Reply::ThawFailed(3), "thaw_failed 3"),
        (Reply::Deadline, "deadline"),
        (Reply::Refused(Refusal::Peer), "refused peer"),
        (Reply::Refused(Refusal::Command), "refused command"),
        (Reply::Refused(Refusal::Volume), "refused volume"),
        (Reply::Refused(Refusal::Profile), "refused profile"),
        (Reply::Refused(Refusal::State), "refused state"),
    ];
    for (reply, line) in lines {
        assert_eq!(reply.render(), line);
    }
}

#[test]
fn an_abort_names_each_machine_and_why() {
    let reply = Reply::Abort(vec![
        (uuid(0), Why::AgentUnavailable),
        (uuid(1), Why::TimedOut),
    ]);
    assert_eq!(
        reply.render(),
        format!(
            "abort {}:agent_unavailable {}:timed_out",
            sample_uuid(0),
            sample_uuid(1)
        )
    );
}

#[test]
fn an_abort_of_every_machine_fits_in_the_bound_of_a_reply() {
    let all: Vec<_> = (0..MAX_ABORTS)
        .map(|index| (uuid(index), Why::AgentUnavailable))
        .collect();
    let line = Reply::Abort(all).render();
    assert!(line.len() < MAX_REPLY, "{}", line.len());
    assert_eq!(line.split(' ').count(), MAX_ABORTS + 1);
}

#[test]
fn an_abort_never_names_more_than_the_bound() {
    let more: Vec<_> = (0..MAX_ABORTS + 20)
        .map(|index| (uuid(index), Why::Failed))
        .collect();
    let line = Reply::Abort(more).render();
    assert_eq!(line.split(' ').count(), MAX_ABORTS + 1);
}

fn every_reply() -> Vec<Reply> {
    vec![
        Reply::Ready(0),
        Reply::Ready(2),
        Reply::Ready(64),
        Reply::Nothing,
        Reply::Busy,
        Reply::Unavailable,
        Reply::Thawed,
        Reply::ThawFailed(3),
        Reply::Deadline,
        Reply::Refused(Refusal::Peer),
        Reply::Refused(Refusal::Command),
        Reply::Refused(Refusal::Volume),
        Reply::Refused(Refusal::Profile),
        Reply::Refused(Refusal::State),
        Reply::Abort(vec![(uuid(0), Why::AgentUnavailable)]),
        Reply::Abort(vec![(uuid(0), Why::Missing), (uuid(1), Why::TimedOut)]),
        Reply::Abort(
            (0..MAX_ABORTS)
                .map(|index| (uuid(index), Why::Failed))
                .collect(),
        ),
    ]
}

#[test]
fn what_the_unit_writes_is_what_the_client_reads() {
    for reply in every_reply() {
        assert_eq!(
            Reply::parse(&reply.render()),
            Ok(reply.clone()),
            "{reply:?}"
        );
    }
}

#[test]
fn every_word_of_why_and_of_a_refusal_has_its_inverse() {
    for why in [
        Why::Missing,
        Why::Changed,
        Why::Unplaced,
        Why::Partial,
        Why::AgentUnavailable,
        Why::TimedOut,
        Why::Failed,
    ] {
        assert_eq!(Why::parse(why.word()), Some(why));
    }
    assert_eq!(Why::parse("Failed"), None);
    assert_eq!(Why::parse(""), None);
    assert_eq!(Refusal::parse("peer"), Some(Refusal::Peer));
    assert_eq!(Refusal::parse("Peer"), None);
    assert_eq!(Refusal::parse("other"), None);
}

#[test]
fn what_the_unit_does_not_write_is_not_read() {
    let one = sample_uuid(0);
    let many = (0..=MAX_ABORTS)
        .map(|index| format!("{}:failed", sample_uuid(index)))
        .collect::<Vec<_>>()
        .join(" ");
    let lines = [
        String::new(),
        "ready".to_owned(),
        "ready +2".to_owned(),
        "ready 02".to_owned(),
        "ready -1".to_owned(),
        "ready 2 3".to_owned(),
        "ready  2".to_owned(),
        "ready 99999999999999999999999999".to_owned(),
        "Ready 2".to_owned(),
        "nothing ".to_owned(),
        "busy now".to_owned(),
        "thaw_failed".to_owned(),
        "refused".to_owned(),
        "refused other".to_owned(),
        "abort uuid:failed".to_owned(),
        format!("abort {one}"),
        format!("abort {one}:nope"),
        format!("abort {one}:failed  {one}:failed"),
        format!("abort {many}"),
        format!("abort {one}:failed\r"),
        format!("abort {one}:fa\u{0}iled"),
        "ready 2\u{e9}".to_owned(),
        "x".repeat(MAX_REPLY + 1),
    ];
    for line in lines {
        let shown: String = line.chars().take(40).collect();
        assert_eq!(Reply::parse(&line), Err(Bad), "{shown:?}");
    }
}

#[test]
fn an_abort_with_no_machine_is_read_as_it_is_written() {
    assert_eq!(Reply::Abort(Vec::new()).render(), "abort");
    assert_eq!(Reply::parse("abort"), Ok(Reply::Abort(Vec::new())));
}
