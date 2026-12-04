//! Showing only the packages of one repository.

use crossterm::event::KeyCode;
use sysdeck_packagekit::{Info, Package, PackageId};

use super::*;
use crate::testing::{press, ready, sent};

fn from(name: &str, source: &str) -> Package {
    Package {
        info: Info::Installed,
        id: PackageId::parse(&format!("{name};1;x86_64;{source}")).unwrap(),
        summary: String::new(),
    }
}

fn installed_list() -> Message {
    Message::List {
        query: Query::Installed,
        result: Ok(vec![
            from("bash", "installed:main"),
            from("docker", "manual:docker"),
            from("zsh", "auto:main"),
        ]),
    }
}

fn narrowed_to_docker() -> PackagesPanel {
    let mut panel = ready(FEDORA);
    panel.apply(Box::new(installed_list()));
    press(&mut panel, KeyCode::Char('o'));
    press(&mut panel, KeyCode::Char('j'));
    press(&mut panel, KeyCode::Enter);
    panel
}

fn names(panel: &PackagesPanel) -> Vec<&str> {
    panel.visible().iter().map(|p| p.id.name()).collect()
}

#[test]
fn the_box_counts_the_packages_of_each_repository() {
    let mut panel = ready(FEDORA);
    panel.apply(Box::new(installed_list()));
    press(&mut panel, KeyCode::Char('o'));
    assert!(panel.captures_text());
    let origins = &panel.picker.as_ref().unwrap().origins;
    assert_eq!(*origins, [("docker".to_owned(), 1), ("main".to_owned(), 2)]);
    press(&mut panel, KeyCode::Esc);
    assert!(panel.picker.is_none() && names(&panel).len() == 3);
}

#[test]
fn choosing_one_narrows_the_list_and_all_widens_it_again() {
    let mut panel = narrowed_to_docker();
    assert_eq!(names(&panel), ["docker"]);
    assert!(sent(&mut panel).is_empty(), "PackageKit is not asked");
    press(&mut panel, KeyCode::Char('o'));
    press(&mut panel, KeyCode::Char('k'));
    press(&mut panel, KeyCode::Enter);
    assert_eq!(names(&panel), ["bash", "docker", "zsh"]);
}

#[test]
fn reading_the_same_list_again_stays_narrowed_and_a_search_does_not() {
    let mut panel = narrowed_to_docker();
    press(&mut panel, KeyCode::Char('r'));
    panel.apply(Box::new(installed_list()));
    assert_eq!(names(&panel), ["docker"]);

    panel.show(Query::Search("x".into()));
    assert!(panel.origin.is_none());
}
