use sysdeck_tray::Image;

use super::*;

fn item(name: &str, status: Status) -> Item {
    Item {
        address: Address::registered(name, ":1.1").unwrap(),
        id: String::new(),
        title: String::new(),
        status,
        icon: None::<Image>,
        menu: None,
        tooltip: None,
    }
}

#[test]
fn an_item_is_added_changed_and_removed() {
    let mut tray = Tray::default();
    tray.apply(Event::Added(item("org.a.A", Status::Active)));
    tray.apply(Event::Added(item("org.b.B", Status::Active)));
    assert_eq!(tray.shown().count(), 2);
    let mut changed = item("org.a.A", Status::Active);
    changed.title = "new".into();
    tray.apply(Event::Changed(changed));
    assert_eq!(tray.shown().count(), 2);
    assert_eq!(tray.at(0).unwrap().title, "new");
    tray.apply(Event::Removed(item("org.a.A", Status::Active).address));
    assert_eq!(tray.at(0).unwrap().address.name, "org.b.B");
}

#[test]
fn a_passive_item_is_kept_but_not_shown() {
    let mut tray = Tray::default();
    tray.apply(Event::Added(item("org.a.A", Status::Passive)));
    assert_eq!(tray.shown().count(), 0);
    tray.apply(Event::Changed(item("org.a.A", Status::NeedsAttention)));
    assert_eq!(tray.shown().count(), 1);
}

#[test]
fn each_button_asks_for_its_own_thing() {
    use smithay_client_toolkit::seat::pointer::{BTN_LEFT, BTN_MIDDLE, BTN_RIGHT};
    assert_eq!(action_of(BTN_LEFT), Some(Action::Activate));
    assert_eq!(action_of(BTN_MIDDLE), Some(Action::SecondaryActivate));
    assert_eq!(action_of(BTN_RIGHT), Some(Action::ContextMenu));
    assert_eq!(action_of(0x113), None);
}

#[test]
fn a_tooltip_says_what_the_app_says_else_its_title_else_its_name() {
    let mut item = item("org.a.A", Status::Active);
    assert_eq!(tip_words(&item), None);
    item.id = "app".into();
    assert_eq!(tip_words(&item), Some(("app".into(), String::new())));
    item.title = "Chat".into();
    assert_eq!(tip_words(&item), Some(("Chat".into(), String::new())));
    item.tooltip = Some(sysdeck_tray::Tooltip {
        title: "Chat".into(),
        text: "3 unread".into(),
    });
    assert_eq!(tip_words(&item), Some(("Chat".into(), "3 unread".into())));
    item.tooltip = Some(sysdeck_tray::Tooltip {
        title: String::new(),
        text: "only text".into(),
    });
    assert_eq!(tip_words(&item), Some((String::new(), "only text".into())));
}
