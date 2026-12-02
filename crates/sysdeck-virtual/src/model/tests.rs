use super::*;

fn link(name: &str, state: LinkState) -> Link {
    Link {
        state,
        ..Link::new("/d", name, Kind::Bridge)
    }
}

#[test]
fn connected_links_come_first_then_by_name_ignoring_case() {
    let list = arrange(vec![
        link("zeta", LinkState::Disconnected),
        link("Alpha", LinkState::Disconnected),
        link("mid", LinkState::Connected),
    ]);
    let names: Vec<_> = list.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["mid", "Alpha", "zeta"]);
}

#[test]
fn the_list_is_cut_at_the_limit() {
    let many = (0..MAX_LINKS + 5)
        .map(|n| link(&format!("br{n:03}"), LinkState::Disconnected))
        .collect();
    assert_eq!(arrange(many).len(), MAX_LINKS);
}

#[test]
fn names_are_cleaned_and_bounded() {
    assert_eq!(clean("a\u{1b}b"), "a?b");
    assert_eq!(clean(&"n".repeat(MAX_NAME + 9)).chars().count(), MAX_NAME);
}
