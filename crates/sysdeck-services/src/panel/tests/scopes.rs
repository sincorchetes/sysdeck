use super::*;

#[test]
fn the_users_own_services_come_first_and_u_goes_to_the_systems_then_to_all() {
    let mut panel = with_both_scopes();
    assert_eq!(panel.scope, Scope::User);
    assert_eq!(names(&panel), ["sshd.service", "backup.service"]);
    assert!(panel.visible().iter().all(|s| s.user));
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::System);
    assert_eq!(names(&panel), ["sshd.service"]);
    assert!(panel.visible().iter().all(|s| !s.user));
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::All);
    assert_eq!(names(&panel).len(), 3);
    press(&mut panel, KeyCode::Char('u'));
    assert_eq!(panel.scope, Scope::User);
}

#[test]
fn a_command_goes_to_the_manager_the_service_belongs_to_and_the_cursor_tells_twins_apart() {
    let mut panel = with_both_scopes();
    press(&mut panel, KeyCode::Char('u'));
    press(&mut panel, KeyCode::Char('u'));
    press(&mut panel, KeyCode::Char('j'));
    assert!(
        !panel.current().unwrap().user,
        "the system's sshd, not the user's"
    );
    press(&mut panel, KeyCode::Char('l'));
    assert_eq!(
        sent(&mut panel),
        [Command::Control {
            unit: "sshd.service".into(),
            action: UnitAction::Reload,
            user: false
        }]
    );
}
