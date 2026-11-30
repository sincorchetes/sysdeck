//! The processes in the tree of the panel.

use super::*;

#[test]
fn the_processes_of_the_list_hang_from_their_cgroups() {
    let mut panel = panel();
    with_processes(&mut panel);

    assert_eq!(
        shown(&panel),
        [
            "system.slice",
            "nginx.service",
            "sshd.service",
            "pid 9",
            "user.slice",
            "pid 7"
        ]
    );
    let out = render(&mut panel);
    assert!(out.contains("9 sshd") && out.contains("7 bash"), "{out}");
    assert!(out.contains("2 processes · your processes"), "{out}");
}

#[test]
fn a_new_list_of_processes_changes_the_tree_without_losing_what_is_folded() {
    let mut panel = panel();
    press(&mut panel, &[KeyCode::Enter]); // fold system.slice
    with_processes(&mut panel);

    assert_eq!(shown(&panel), ["system.slice", "user.slice", "pid 7"]);

    panel.apply(Box::new(Message::Processes(Ok(vec![]))));
    assert_eq!(shown(&panel), ["system.slice", "user.slice"]);
}

#[test]
fn p_hides_the_processes_and_shows_them_again() {
    let mut panel = panel();
    with_processes(&mut panel);

    press(&mut panel, &[KeyCode::Char('p')]);
    assert_eq!(shown(&panel).len(), 4, "only the cgroups");
    assert!(!render(&mut panel).contains("processes ·"));

    press(&mut panel, &[KeyCode::Char('p')]);
    assert_eq!(shown(&panel).len(), 6);
}

#[test]
fn a_and_o_ask_the_process_job_for_every_process_or_only_the_users() {
    let mut panel = panel();
    let (commands, mut asked) = mpsc::channel(4);
    panel.commands = Some(commands);

    press(&mut panel, &[KeyCode::Char('a'), KeyCode::Char('o')]);

    assert_eq!(asked.try_recv().unwrap(), Command::ShowAll);
    assert_eq!(asked.try_recv().unwrap(), Command::ShowOwn);
}

#[test]
fn a_and_o_do_nothing_before_the_process_job_runs() {
    let mut panel = panel();

    press(&mut panel, &[KeyCode::Char('a'), KeyCode::Char('o')]);

    assert_eq!(panel.view, View::Cgroups);
}
