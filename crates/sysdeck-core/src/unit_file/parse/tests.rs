use super::*;

fn service(name: &str) -> ServiceSpec {
    ServiceSpec {
        name: name.into(),
        description: "Sync my notes".into(),
        command: "/usr/bin/rsync -a /a /b".into(),
        kind: Kind::Simple,
        restart: Restart::OnFailure,
        working_dir: "/home/ana".into(),
        target: Target::Default,
    }
}

fn timer(name: &str, when: When, persistent: bool) -> TimerSpec {
    TimerSpec {
        name: name.into(),
        activates: String::new(),
        when,
        persistent,
    }
}

fn round_trip(unit: NewUnit) {
    let file = unit.file_name();
    assert_eq!(parse(&file, &unit.render()), Some(unit));
}

#[test]
fn every_service_and_timer_that_is_written_is_read_back_as_it_was() {
    round_trip(NewUnit::Service(service("sync")));
    let mut oneshot = service("job");
    oneshot.kind = Kind::Oneshot;
    oneshot.restart = Restart::No;
    oneshot.working_dir.clear();
    oneshot.target = Target::Manual;
    round_trip(NewUnit::Service(oneshot));
    let mut graphical = service("g");
    graphical.target = Target::GraphicalSession;
    graphical.restart = Restart::Always;
    round_trip(NewUnit::Service(graphical));
    for when in [
        When::Calendar("Mon *-*-* 08:00".into()),
        When::AfterBoot("15min".into()),
        When::Every("1h".into()),
    ] {
        // Only a calendar timer writes `Persistent`, so only there does it say anything.
        let persistent = matches!(when, When::Calendar(_));
        round_trip(NewUnit::Timer(timer("tick", when.clone(), persistent)));
        round_trip(NewUnit::Timer(timer("tick", when, false)));
    }
    let mut other = timer("t", When::Calendar("daily".into()), true);
    other.activates = "backup.service".into();
    round_trip(NewUnit::Timer(other));
}

#[test]
fn a_file_that_was_edited_or_written_by_hand_is_not_taken() {
    let ours = NewUnit::Service(service("sync")).render();
    assert!(parse("sync.service", &format!("{ours}Environment=A=b\n")).is_none());
    assert!(
        parse("sync.service", &ours.replace("rsync", "evil")).is_some(),
        "still ours"
    );
    assert!(parse("sync.service", &ours.replace("Type=simple", "Type=notify")).is_none());
    assert!(parse("sync.service", "[Service]\nExecStart=/bin/true\n").is_none());
    assert!(parse("sync.service", "").is_none());
    assert!(parse("sync.service", "not a unit").is_none());
    assert!(parse("sync.socket", &ours).is_none());
}

#[test]
fn a_file_that_a_spec_would_refuse_is_not_taken() {
    let mut spec = service("sync");
    spec.command = "relative/path".into();
    assert!(parse("sync.service", &spec.render()).is_none());
}
