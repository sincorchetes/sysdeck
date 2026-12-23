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

#[test]
fn a_verdict_becomes_its_reply() {
    assert_eq!(Reply::from(&Verdict::Ready { frozen: 4 }), Reply::Ready(4));
    assert_eq!(Reply::from(&Verdict::Nothing), Reply::Nothing);
    let why = vec![(uuid(2), Why::Failed)];
    assert_eq!(Reply::from(&Verdict::Abort(why.clone())), Reply::Abort(why));
}
