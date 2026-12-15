use super::*;

fn path(n: usize) -> String {
    format!("{SESSION_FOLDER}app/t{n}")
}

#[test]
fn a_session_goes_from_created_to_selected_to_started() {
    let mut sessions = Sessions::default();
    sessions.create(&path(1), "org.example").unwrap();
    assert_eq!(sessions.step_of(&path(1)), Some(Step::Created));
    sessions.advance(&path(1), Step::Selected).unwrap();
    sessions.advance(&path(1), Step::Started).unwrap();
    assert_eq!(sessions.step_of(&path(1)), Some(Step::Started));
}

#[test]
fn it_cannot_start_before_it_chose_or_choose_after_starting() {
    let mut sessions = Sessions::default();
    sessions.create(&path(1), "").unwrap();
    assert_eq!(
        sessions.advance(&path(1), Step::Started),
        Err(Refused::WrongStep)
    );
    sessions.advance(&path(1), Step::Selected).unwrap();
    sessions.advance(&path(1), Step::Selected).unwrap();
    sessions.advance(&path(1), Step::Started).unwrap();
    assert_eq!(
        sessions.advance(&path(1), Step::Selected),
        Err(Refused::WrongStep)
    );
    assert_eq!(
        sessions.advance(&path(1), Step::Created),
        Err(Refused::WrongStep)
    );
}

#[test]
fn an_unknown_session_is_refused() {
    let mut sessions = Sessions::default();
    assert_eq!(
        sessions.advance(&path(9), Step::Selected),
        Err(Refused::Unknown)
    );
}

#[test]
fn the_number_of_sessions_is_bounded_and_a_closed_one_frees_its_place() {
    let mut sessions = Sessions::default();
    for n in 0..MOST_SESSIONS {
        sessions.create(&path(n), "").unwrap();
    }
    assert_eq!(sessions.create(&path(99), ""), Err(Refused::TooMany));
    assert!(sessions.close(&path(0)));
    assert!(!sessions.close(&path(0)));
    sessions.create(&path(99), "").unwrap();
}

#[test]
fn a_name_twice_or_too_long_or_out_of_place_is_refused() {
    let mut sessions = Sessions::default();
    sessions.create(&path(1), "").unwrap();
    assert_eq!(sessions.create(&path(1), ""), Err(Refused::Duplicate));
    let long = "a".repeat(MOST_LENGTH + 1);
    assert_eq!(sessions.create(&path(2), &long), Err(Refused::TooLong));
    assert_eq!(
        sessions.create(&format!("{SESSION_FOLDER}{long}"), ""),
        Err(Refused::TooLong)
    );
    assert_eq!(sessions.create("/org/other/s", ""), Err(Refused::BadPath));
}

#[test]
fn the_longest_allowed_name_is_kept() {
    let mut sessions = Sessions::default();
    let fill = MOST_LENGTH - SESSION_FOLDER.len();
    let name = format!("{SESSION_FOLDER}{}", "a".repeat(fill));
    assert_eq!(name.len(), MOST_LENGTH);
    sessions.create(&name, &"b".repeat(MOST_LENGTH)).unwrap();
}

#[test]
fn a_request_handle_must_be_in_the_request_folder() {
    assert_eq!(check_request(&format!("{REQUEST_FOLDER}x/1")), Ok(()));
    assert_eq!(check_request(&path(1)), Err(Refused::BadPath));
}

fn wanting(pointer: bool, screens: bool, windows: bool) -> Wanted {
    Wanted {
        pointer,
        screens,
        windows,
        multiple: false,
        picture: false,
    }
}

#[test]
fn what_the_program_asked_for_is_kept_and_it_can_change_its_mind() {
    let mut sessions = Sessions::default();
    sessions.create(&path(1), "").unwrap();
    assert_eq!(sessions.wanted(&path(1)), Wanted::default());
    sessions
        .select(&path(1), wanting(true, true, false))
        .unwrap();
    assert_eq!(sessions.wanted(&path(1)), wanting(true, true, false));
    sessions
        .select(&path(1), wanting(false, false, true))
        .unwrap();
    assert_eq!(sessions.wanted(&path(1)), wanting(false, false, true));
    // A session that is not there asked for nothing.
    assert_eq!(sessions.wanted(&path(9)), Wanted::default());
}

#[test]
fn selecting_is_refused_for_an_unknown_session_or_one_that_started() {
    let mut sessions = Sessions::default();
    let all = wanting(true, true, true);
    assert_eq!(sessions.select(&path(9), all), Err(Refused::Unknown));
    sessions.create(&path(1), "").unwrap();
    sessions.select(&path(1), all).unwrap();
    sessions.advance(&path(1), Step::Started).unwrap();
    assert_eq!(
        sessions.select(&path(1), Wanted::default()),
        Err(Refused::WrongStep)
    );
    // What it said before stays.
    assert_eq!(sessions.wanted(&path(1)), all);
}
