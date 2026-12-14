use zbus::{OwnedVariant, Variant};

use super::*;

fn properties_with(
    name: &str,
    pixmaps: Vec<(i32, i32, Vec<u8>)>,
    title: &str,
    text: &str,
) -> Properties {
    let raw: Raw = (name.to_owned(), pixmaps, title.to_owned(), text.to_owned());
    let value = OwnedVariant::try_from(Variant::from(raw)).unwrap();
    Properties::from([("ToolTip".to_owned(), value)])
}

fn properties(title: &str, text: &str) -> Properties {
    properties_with("", Vec::new(), title, text)
}

#[test]
fn the_title_and_the_text_are_read_and_the_markup_goes() {
    let said = properties("Chat", "<b>3</b> new &amp; <i>unread</i><br/>messages");
    let tip = read(&said, &[]).unwrap();
    assert_eq!(tip.title, "Chat");
    assert_eq!(tip.text, "3 new & unreadmessages");
    assert_eq!(tip.icon, None);
}

#[test]
fn what_is_empty_or_not_a_tooltip_is_none() {
    assert_eq!(read(&properties("", ""), &[]), None);
    assert_eq!(read(&Properties::new(), &[]), None);
    let wrong = Properties::from([(
        "ToolTip".to_owned(),
        OwnedVariant::try_from(Variant::from("no")).unwrap(),
    )]);
    assert_eq!(read(&wrong, &[]), None);
}

#[test]
fn a_text_is_made_safe_and_short() {
    let tip = read(&properties("a\u{1b}b", &"x".repeat(500)), &[]).unwrap();
    assert_eq!(tip.title, "ab");
    assert_eq!(tip.text.chars().count(), crate::text::MOST);
}

#[test]
fn a_tooltip_can_be_only_a_picture_and_it_comes_from_its_pixmaps() {
    let pixmaps = vec![(1, 1, vec![255, 0, 255, 0])];
    let tip = read(&properties_with("", pixmaps, "", ""), &[]).unwrap();
    assert_eq!(tip.icon.unwrap().pixels, [0, 255, 0, 255]);
    assert_eq!((tip.title.as_str(), tip.text.as_str()), ("", ""));
}

#[test]
fn a_picture_that_is_wrong_is_left_out_but_the_words_stay() {
    let bad = vec![(3, 3, vec![0; 5])];
    let tip = read(&properties_with("no-such-icon", bad, "Chat", ""), &[]).unwrap();
    assert_eq!((tip.icon, tip.title.as_str()), (None, "Chat"));
}
