use std::sync::mpsc;
use std::time::Duration;

use sysdeck_testutil::PrivateBus;

use zbus::OwnedVariant;

use super::read::{entry, label};
use super::*;

fn owned(value: impl Into<Variant<'static>>) -> OwnedVariant {
    OwnedVariant::try_from(value.into()).unwrap()
}

fn node(id: i32, properties: &[(&str, OwnedVariant)], kids: Vec<Layout>) -> Layout {
    let properties = properties
        .iter()
        .map(|(key, value)| ((*key).to_owned(), value.try_clone().unwrap()))
        .collect();
    (id, properties, kids.into_iter().map(owned).collect())
}

fn parsed(layout: Layout) -> Entry {
    entry(layout, 0, &mut 0, &[]).unwrap()
}

#[test]
fn a_label_loses_the_underscore_of_its_key_and_is_made_safe() {
    assert_eq!(label("_File"), "File");
    assert_eq!(label("Snake__case"), "Snake_case");
    assert_eq!(label("a\nb\u{1b}"), "ab");
    assert_eq!(label("trailing_"), "trailing");
}

#[test]
fn an_entry_is_what_its_properties_say_and_what_is_missing_is_the_usual() {
    let menu = parsed(node(
        0,
        &[],
        vec![
            node(1, &[("label", owned("_Open"))], vec![]),
            node(2, &[("type", owned("separator"))], vec![]),
            node(
                3,
                &[("label", owned("Hidden")), ("visible", owned(false))],
                vec![],
            ),
            node(
                4,
                &[
                    ("label", owned("Mute")),
                    ("enabled", owned(false)),
                    ("toggle-type", owned("checkmark")),
                    ("toggle-state", owned(1_i32)),
                ],
                vec![],
            ),
        ],
    ));
    let ids: Vec<i32> = menu.children.iter().map(|e| e.id).collect();
    assert_eq!(ids, [1, 2, 4]);
    let [open, separator, mute] = &menu.children[..] else {
        panic!("three entries");
    };
    assert_eq!(
        (open.label.as_str(), open.enabled, open.toggle),
        ("Open", true, None)
    );
    assert_eq!(separator.kind, Kind::Separator);
    assert_eq!(
        (mute.enabled, mute.toggle),
        (false, Some(Toggle::Check(true)))
    );
}

#[test]
fn a_menu_cannot_be_deeper_or_larger_than_the_limits() {
    let mut deep = node(99, &[], vec![]);
    for id in 0..20 {
        deep = node(id, &[], vec![deep]);
    }
    let mut depth = 0;
    let mut level = &parsed(deep);
    while let Some(child) = level.children.first() {
        depth += 1;
        level = child;
    }
    assert_eq!(depth, MOST_DEPTH);
    // What is below is not lost: the entry says it opens a submenu to be asked for later.
    assert!(level.lazy);
    assert!(level.children.is_empty());

    let wide = node(0, &[], (1..200).map(|id| node(id, &[], vec![])).collect());
    assert_eq!(parsed(wide).children.len(), MOST_IN_MENU);

    let sections = (0..10).map(|section| {
        node(
            1000 + section,
            &[],
            (0..60).map(|id| node(id, &[], vec![])).collect(),
        )
    });
    let all = parsed(node(0, &[], sections.collect()));
    let count: usize = all.children.iter().map(|s| 1 + s.children.len()).sum();
    assert!(count < MOST_IN_ALL, "{count}");
}

/// What an app serves for its menu.
struct App {
    clicked: mpsc::Sender<i32>,
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl App {
    fn get_layout(&self, parent: i32, _depth: i32, _names: Vec<String>) -> (u32, Layout) {
        if parent == 7 {
            let kids = vec![node(8, &[("label", owned("Late"))], vec![])];
            return (1, node(7, &[], kids));
        }
        let later = [
            ("label", owned("More")),
            ("children-display", owned("submenu")),
        ];
        let kids = vec![
            node(1, &[("label", owned("_Quit"))], vec![]),
            node(7, &later, vec![]),
        ];
        (1, node(0, &[], kids))
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn event(&self, id: i32, kind: &str, _data: OwnedVariant, _at: u32) {
        if kind == "clicked" {
            self.clicked.send(id).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_menu_is_read_from_an_app_and_a_choice_reaches_it() {
    let bus = PrivateBus::start();
    let (clicked, clicks) = mpsc::channel();
    let app = bus.connect().await;
    app.object_server()
        .at("/Menu", App { clicked })
        .await
        .unwrap();
    app.request_name("org.test.Menu").await.unwrap();
    let address = Address::registered("org.test.Menu", ":1.1").unwrap();

    let reader = bus.connect().await;
    let menu = fetch(&reader, &address, "/Menu").await.unwrap();
    assert_eq!(menu.children.len(), 2);
    assert_eq!(menu.children[0].label, "Quit");
    // A submenu that is empty until asked says so, and is filled when it is.
    assert!(menu.children[1].lazy);
    let late = fetch_children(&reader, &address, "/Menu", 7).await.unwrap();
    assert_eq!(late[0].label, "Late");

    click(&reader, &address, "/Menu", 1);
    assert_eq!(clicks.recv_timeout(Duration::from_secs(3)).unwrap(), 1);
    assert!(fetch(&reader, &address, "/Nothing").await.is_none());
}

#[test]
fn a_shortcut_is_written_with_plus_signs_and_the_first_one_is_the_one_shown() {
    let combos = vec![
        vec!["Control".to_owned(), "Shift".to_owned(), "T".to_owned()],
        vec!["F5".to_owned()],
    ];
    let with = |value: OwnedVariant| {
        node(
            1,
            &[("label", owned("Reopen")), ("shortcut", value)],
            vec![],
        )
    };
    assert_eq!(parsed(with(owned(combos))).shortcut, "Ctrl+Shift+T");
    assert_eq!(parsed(with(owned("not a list"))).shortcut, "");
    assert_eq!(parsed(node(1, &[], vec![])).shortcut, "");
}

#[test]
fn the_icon_of_an_entry_comes_from_its_bytes_and_a_bad_one_is_left_out() {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[1, 2, 3, 255])
        .unwrap();
    let good = parsed(node(1, &[("icon-data", owned(png))], vec![]));
    assert_eq!(good.icon.unwrap().pixels, [3, 2, 1, 255]);
    let bad = parsed(node(1, &[("icon-data", owned(vec![1_u8, 2, 3]))], vec![]));
    assert_eq!(bad.icon, None);
    let separator = parsed(node(
        1,
        &[("type", owned("separator")), ("icon-name", owned("x"))],
        vec![],
    ));
    assert_eq!(separator.icon, None);
}

#[test]
fn the_icon_of_an_entry_can_be_a_drawing_too() {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#00ff00"/></svg>"##;
    let entry = parsed(node(
        1,
        &[("icon-data", owned(svg.as_bytes().to_vec()))],
        vec![],
    ));
    assert!(entry.icon.is_some_and(|i| i.pixels[1] == 255));
}
