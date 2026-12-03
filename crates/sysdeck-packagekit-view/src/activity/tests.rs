use sysdeck_packagekit::Package;

use super::*;

fn progress(status: Status, percent: Option<u8>) -> Event {
    Event::Progress(Progress { status, percent })
}

fn package(info: Info, name: &str) -> Event {
    Event::Package(Package {
        info,
        id: PackageId::parse(&format!("{name};1.0;x86_64;repo")).unwrap(),
        summary: String::new(),
    })
}

#[test]
fn a_phase_is_logged_once_however_often_its_percentage_moves() {
    let mut activity = Activity::new("t");
    for percent in [1, 2, 3] {
        activity.take(progress(Status::Downloading, Some(percent)));
    }
    assert_eq!(activity.log, [Entry::Phase(Status::Downloading)]);
    assert_eq!(activity.progress.unwrap().percent, Some(3));
}

#[test]
fn phases_that_say_nothing_are_not_logged() {
    let mut activity = Activity::new("t");
    for status in [Status::Waiting, Status::Other, Status::Finished] {
        activity.take(progress(status, None));
    }
    assert!(activity.log.is_empty());
}

#[test]
fn a_package_repeated_at_once_is_one_line_and_a_new_action_on_it_is_another() {
    let mut activity = Activity::new("t");
    activity.take(package(Info::Downloading, "bash"));
    activity.take(package(Info::Downloading, "bash"));
    activity.take(package(Info::Installing, "bash"));
    assert_eq!(activity.log.len(), 2);
}

#[test]
fn the_log_keeps_only_the_newest_lines() {
    let mut activity = Activity::new("t");
    for n in 0..MOST_LINES + 5 {
        activity.take(package(Info::Installing, &format!("p{n}")));
    }
    assert_eq!(activity.log.len(), MOST_LINES);
    assert!(matches!(&activity.log[0], Entry::Package(_, id) if id.name() == "p5"));
}

#[test]
fn reading_upwards_holds_the_place_while_lines_arrive_and_following_stays_at_the_end() {
    let mut activity = Activity::new("t");
    activity.take(package(Info::Installing, "a"));
    activity.take(package(Info::Installing, "b"));
    activity.take(package(Info::Installing, "c"));
    assert_eq!(activity.back, 0);
    activity.handle_key(KeyCode::Up);
    activity.take(package(Info::Installing, "d"));
    assert_eq!(activity.back, 2);
    activity.scroll(-10);
    assert_eq!(activity.back, 0);
}

#[test]
fn c_asks_to_stop_while_it_runs_and_it_closes_only_once_over() {
    let mut activity = Activity::new("t");
    assert_eq!(activity.handle_key(KeyCode::Esc), Asked::Nothing);
    assert_eq!(activity.handle_key(KeyCode::Char('c')), Asked::Cancel);
    activity.finish("done", true);
    assert_eq!(activity.handle_key(KeyCode::Char('c')), Asked::Nothing);
    for key in [KeyCode::Esc, KeyCode::Enter, KeyCode::Char('q')] {
        assert_eq!(activity.handle_key(key), Asked::Close, "{key:?}");
    }
}

#[test]
fn nothing_is_heard_after_the_end() {
    let mut activity = Activity::new("t");
    activity.finish("done", true);
    activity.take(package(Info::Installing, "late"));
    activity.take(progress(Status::Installing, Some(1)));
    assert!(activity.log.is_empty() && activity.progress.is_none());
}
