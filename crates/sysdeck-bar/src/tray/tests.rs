use sysdeck_tray::Image;

use super::*;

fn item(name: &str, status: Status) -> Item {
    Item {
        address: Address::registered(name, ":1.1").unwrap(),
        id: String::new(),
        title: String::new(),
        status,
        icon: None::<Image>,
        attention: None,
        overlay: None,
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

fn words(picture: Option<Image>, title: &str, text: &str) -> Option<Words> {
    Some(Words {
        picture,
        title: title.into(),
        text: text.into(),
    })
}

fn picture(blue: u8) -> Image {
    Image {
        width: 1,
        height: 1,
        pixels: vec![blue, 0, 0, 255],
    }
}

#[test]
fn a_tooltip_says_what_the_app_says_else_its_title_else_its_name() {
    let mut item = item("org.a.A", Status::Active);
    assert_eq!(tip_words(&item), None);
    item.id = "app".into();
    assert_eq!(tip_words(&item), words(None, "app", ""));
    item.title = "Chat".into();
    assert_eq!(tip_words(&item), words(None, "Chat", ""));
    let tip = |icon, title: &str, text: &str| {
        Some(sysdeck_tray::Tooltip {
            icon,
            title: title.into(),
            text: text.into(),
        })
    };
    item.tooltip = tip(None, "Chat", "3 unread");
    assert_eq!(tip_words(&item), words(None, "Chat", "3 unread"));
    item.tooltip = tip(None, "", "only text");
    assert_eq!(tip_words(&item), words(None, "", "only text"));
    // A tooltip that is only a picture is not given a name it did not ask for.
    item.tooltip = tip(Some(picture(7)), "", "");
    assert_eq!(tip_words(&item), words(Some(picture(7)), "", ""));
}

#[test]
fn an_item_that_needs_attention_shows_that_icon_and_falls_back_to_its_own() {
    let mut item = item("org.a.A", Status::Active);
    item.icon = Some(picture(1));
    item.attention = Some(picture(2));
    item.overlay = Some(picture(3));
    let shown = |item: &Item| icon_of(item).picture.map(|i| i.pixels[0]);
    assert_eq!(shown(&item), Some(1));
    assert_eq!(icon_of(&item).overlay.map(|i| i.pixels[0]), Some(3));
    item.status = Status::NeedsAttention;
    assert_eq!(shown(&item), Some(2));
    item.attention = None;
    assert_eq!(shown(&item), Some(1));
}
