use super::*;

fn unit(name: &str, memory: u64) -> UnitUsage {
    UnitUsage {
        name: name.into(),
        memory_bytes: Some(memory),
        ..UnitUsage::default()
    }
}

fn names(panel: &TasksPanel) -> Vec<String> {
    match &panel.usage {
        Load::Ready(units) => units.iter().map(|u| u.name.clone()).collect(),
        other => panic!("not ready: {other:?}"),
    }
}

fn loaded() -> TasksPanel {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Usage(Ok(vec![
        unit("b.service", 10),
        unit("a.service", 30),
        unit("c.service", 20),
    ]))));
    panel
}

#[test]
fn the_panel_is_named_and_titled() {
    let panel = TasksPanel::new();
    assert_eq!(panel.id(), ID);
    assert_eq!(panel.icon(), "\u{f0e4}");
    assert_eq!(t!("title", locale = "en-US"), "Tasks");
    assert_eq!(t!("title", locale = "es-ES"), "Tareas");
    assert!(panel.help().contains("s: sort"));
}

#[test]
fn nothing_is_started_until_the_panel_is_opened() {
    let mut panel = TasksPanel::new();
    assert_eq!(panel.usage, Load::Idle);
    assert!(panel.on_start().is_empty());
}

#[test]
fn opening_the_panel_starts_one_job_and_only_once() {
    let mut panel = TasksPanel::new();
    let jobs = panel.on_open();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].panel(), ID);
    assert_eq!(panel.usage, Load::Loading);
    assert!(panel.on_open().is_empty(), "the job keeps running");
}

#[test]
fn reopening_a_loaded_panel_starts_nothing() {
    assert!(loaded().on_open().is_empty());
}

#[test]
fn services_arrive_sorted_by_the_current_key() {
    // The default key is CPU, which none has: ties fall back to the name.
    assert_eq!(names(&loaded()), ["a.service", "b.service", "c.service"]);
}

#[test]
fn s_cycles_the_sort_key_and_reorders_the_list() {
    let mut panel = loaded();
    assert!(panel.handle_key(KeyCode::Char('s'), Focus::Work).is_empty());
    assert_eq!(panel.sort, SortKey::Memory);
    assert_eq!(names(&panel), ["a.service", "c.service", "b.service"]);
    panel.handle_key(KeyCode::Char('s'), Focus::Work);
    assert_eq!(panel.sort, SortKey::Tasks);
}

#[test]
fn the_sort_key_survives_a_new_sample() {
    let mut panel = loaded();
    panel.handle_key(KeyCode::Char('s'), Focus::Work);
    panel.apply(Box::new(Message::Usage(Ok(vec![
        unit("x.service", 1),
        unit("y.service", 9),
    ]))));
    assert_eq!(names(&panel), ["y.service", "x.service"]);
}

#[test]
fn sorting_before_the_data_arrives_only_changes_the_key() {
    let mut panel = TasksPanel::new();
    panel.handle_key(KeyCode::Char('s'), Focus::Work);
    assert_eq!(panel.sort, SortKey::Memory);
    assert_eq!(panel.usage, Load::Idle);
}

#[test]
fn scroll_keys_move_the_list_and_sorting_goes_back_to_the_top() {
    let mut panel = loaded();
    panel.handle_key(KeyCode::PageDown, Focus::Work);
    assert_eq!(panel.scroll.offset(), 10);
    panel.handle_key(KeyCode::Char('s'), Focus::Work);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn keys_do_nothing_from_the_sidebar() {
    let mut panel = loaded();
    panel.handle_key(KeyCode::Char('s'), Focus::Sidebar);
    panel.handle_key(KeyCode::PageDown, Focus::Sidebar);
    assert_eq!(panel.sort, SortKey::Cpu);
    assert_eq!(panel.scroll.offset(), 0);
}

#[test]
fn an_error_is_kept_and_the_next_sample_clears_it() {
    let mut panel = TasksPanel::new();
    panel.apply(Box::new(Message::Usage(Err("no bus".into()))));
    assert_eq!(panel.usage, Load::Failed("no bus".into()));
    panel.apply(Box::new(Message::Usage(Ok(vec![unit("a.service", 1)]))));
    assert_eq!(names(&panel), ["a.service"]);
}

#[test]
fn messages_of_another_type_are_ignored() {
    let mut panel = loaded();
    panel.apply(Box::new(42_u8));
    assert_eq!(names(&panel).len(), 3);
}
