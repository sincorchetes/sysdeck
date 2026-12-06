use super::*;
use crate::unit_file::Target;

fn render(unit: &NewUnit) -> String {
    let mut config = Config::default();
    add(&mut config, unit);
    config.render()
}

fn service() -> ServiceSpec {
    ServiceSpec {
        name: "sync".into(),
        description: "Sync my notes".into(),
        command: "/usr/bin/rsync -a /a /b".into(),
        kind: Kind::Simple,
        restart: Restart::OnFailure,
        working_dir: "/home/ana".into(),
        target: Target::Default,
    }
}

#[test]
fn a_service_becomes_a_user_service_of_the_configuration() {
    assert_eq!(
        render(&NewUnit::Service(service())),
        "systemd.user.services.sync = { description = \"Sync my notes\"; \
         serviceConfig = { Type = \"simple\"; ExecStart = \"/usr/bin/rsync -a /a /b\"; \
         Restart = \"on-failure\"; WorkingDirectory = \"/home/ana\"; }; \
         wantedBy = [ \"default.target\" ]; };\n"
    );
}

#[test]
fn a_oneshot_that_nothing_wants_has_no_restart_and_no_wanted_by() {
    let mut spec = service();
    spec.kind = Kind::Oneshot;
    spec.working_dir.clear();
    spec.target = Target::Manual;
    let text = render(&NewUnit::Service(spec));
    assert!(
        !text.contains("Restart")
            && !text.contains("wantedBy")
            && !text.contains("WorkingDirectory")
    );
}

#[test]
fn a_timer_becomes_a_user_timer_with_what_it_runs() {
    let spec = TimerSpec {
        name: "sync".into(),
        activates: String::new(),
        when: When::Calendar("daily".into()),
        persistent: true,
    };
    assert_eq!(
        render(&NewUnit::Timer(spec)),
        "systemd.user.timers.sync = { timerConfig = { OnCalendar = \"daily\"; \
         Persistent = true; Unit = \"sync.service\"; }; wantedBy = [ \"timers.target\" ]; };\n"
    );
}

#[test]
fn an_every_timer_also_starts_after_boot() {
    let spec = TimerSpec {
        name: "t".into(),
        activates: "x.service".into(),
        when: When::Every("1h".into()),
        persistent: true,
    };
    let text = render(&NewUnit::Timer(spec));
    assert!(text.contains("OnUnitActiveSec = \"1h\"; OnBootSec = \"1min\";"));
    assert!(!text.contains("Persistent"), "only calendar timers have it");
    assert!(text.contains("Unit = \"x.service\""));
}

#[test]
fn what_is_in_a_value_cannot_leave_its_string() {
    let mut spec = service();
    spec.description = "x\"; evil = 1; \"${y}".into();
    let text = render(&NewUnit::Service(spec));
    assert!(text.contains(r#""x\"; evil = 1; \"\${y}""#), "{text}");
}
