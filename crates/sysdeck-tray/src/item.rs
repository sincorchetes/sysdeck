//! One item of the tray, as the app says it with `GetAll` on `org.kde.StatusNotifierItem`.
//! Every property is untrusted and optional: what is wrong is left out, never an error.

use std::collections::HashMap;
use std::path::PathBuf;

use zbus::OwnedVariant as OwnedValue;

use crate::address::Address;
use crate::image::Image;
use crate::picture;
use crate::text::clean;
use crate::theme;
use crate::tooltip::{self, Tooltip};

/// The side of an icon in the bar, in pixels.
pub const WANTED: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not worth showing.
    Passive,
    Active,
    NeedsAttention,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub address: Address,
    pub id: String,
    pub title: String,
    pub status: Status,
    pub icon: Option<Image>,
    /// What it shows instead of the icon while it `NeedsAttention`.
    pub attention: Option<Image>,
    /// A small picture over a corner of the icon (a badge, a mark of the state).
    pub overlay: Option<Image>,
    /// The object of its menu (`com.canonical.dbusmenu`), if it has one.
    pub menu: Option<String>,
    /// What it says when the pointer rests on it, if it says anything.
    pub tooltip: Option<Tooltip>,
}

pub type Properties = HashMap<String, OwnedValue>;

impl Item {
    pub fn read(address: Address, properties: &Properties, themes: &[PathBuf]) -> Self {
        let say = |key: &str| text(properties, key);
        let extra = say("IconThemePath");
        let roots = if extra.is_empty() {
            themes.to_vec()
        } else {
            [theme::roots(Some(&extra), None, ""), themes.to_vec()].concat()
        };
        let picture = |pixmaps, name| picture::of(properties, pixmaps, name, &roots, WANTED);
        Self {
            address,
            id: clean(&say("Id")),
            title: clean(&say("Title")),
            status: status(&say("Status")),
            icon: picture("IconPixmap", "IconName"),
            attention: picture("AttentionIconPixmap", "AttentionIconName"),
            overlay: picture("OverlayIconPixmap", "OverlayIconName"),
            menu: menu(properties),
            tooltip: tooltip::read(properties, &roots),
        }
    }
}

fn text(properties: &Properties, key: &str) -> String {
    properties
        .get(key)
        .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default()
}

fn status(name: &str) -> Status {
    match name {
        "Passive" => Status::Passive,
        "NeedsAttention" => Status::NeedsAttention,
        _ => Status::Active,
    }
}

fn menu(properties: &Properties) -> Option<String> {
    let value = properties.get("Menu")?.try_clone().ok()?;
    let path = zbus::OwnedObjectPath::try_from(value).ok()?;
    (path.as_str() != "/").then(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use zbus::Variant as Value;

    use super::*;

    fn address() -> Address {
        Address::registered("org.app.Tray", ":1.1").unwrap()
    }

    fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).unwrap()
    }

    #[test]
    fn what_an_app_says_is_made_safe() {
        let properties = Properties::from([
            ("Id".into(), owned("app\u{1b}[0m")),
            ("Title".into(), owned("A\nB")),
            ("Status".into(), owned("NeedsAttention")),
        ]);
        let item = Item::read(address(), &properties, &[]);
        assert_eq!(item.id, "app[0m");
        assert_eq!(item.title, "AB");
        assert_eq!(item.status, Status::NeedsAttention);
        assert_eq!(item.icon, None);
    }

    #[test]
    fn what_is_missing_or_of_another_type_is_left_out() {
        let properties = Properties::from([
            ("Title".into(), owned(7_u32)),
            ("IconPixmap".into(), owned("not a list")),
        ]);
        let item = Item::read(address(), &properties, &[]);
        assert_eq!(item.title, "");
        assert_eq!(item.status, Status::Active);
        assert_eq!(item.icon, None);
        assert_eq!(item.menu, None);
    }

    #[test]
    fn the_pixmap_nearest_to_the_wanted_size_wins() {
        let square = |side: i32| (side, side, vec![0_u8; (side * side * 4) as usize]);
        let list = vec![square(16), square(32), square(64), (2, 2, vec![0; 3])];
        let properties = Properties::from([("IconPixmap".into(), owned(list))]);
        let found = picture::of(&properties, "IconPixmap", "IconName", &[], WANTED);
        assert_eq!(found.unwrap().width, 32);
    }

    #[test]
    fn the_icon_of_attention_and_the_overlay_are_said_apart_from_the_icon() {
        let pixel = |b: u8| vec![(1_i32, 1_i32, vec![255, 0, 0, b])];
        let properties = Properties::from([
            ("IconPixmap".into(), owned(pixel(1))),
            ("AttentionIconPixmap".into(), owned(pixel(2))),
            ("OverlayIconPixmap".into(), owned(pixel(3))),
        ]);
        let item = Item::read(address(), &properties, &[]);
        let blue = |image: Option<Image>| image.map(|i| i.pixels[0]);
        assert_eq!(blue(item.icon), Some(1));
        assert_eq!(blue(item.attention), Some(2));
        assert_eq!(blue(item.overlay), Some(3));
        let none = Item::read(address(), &Properties::new(), &[]);
        assert_eq!((none.attention, none.overlay), (None, None));
    }

    #[test]
    fn a_menu_is_an_object_path_that_is_not_the_root() {
        let path = |p: &str| zbus::ObjectPath::try_from(p.to_owned()).unwrap();
        let with = |p: &str| Properties::from([("Menu".into(), owned(path(p)))]);
        assert_eq!(menu(&with("/MenuBar")).as_deref(), Some("/MenuBar"));
        assert_eq!(menu(&with("/")), None);
    }
}
