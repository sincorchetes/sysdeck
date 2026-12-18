use super::*;

fn offered(types: &[&str]) -> Vec<String> {
    types.iter().map(|t| (*t).to_owned()).collect()
}

fn both() -> Reads {
    Reads::of(Limits::default(), false)
}

#[test]
fn the_best_text_is_taken_and_a_text_wins_over_an_image() {
    let pick = pick(
        &offered(&["image/png", "text/plain", "UTF8_STRING"]),
        both(),
    )
    .unwrap();
    assert_eq!((pick.mime.as_str(), pick.image), ("text/plain", false));
    assert_eq!(pick.limit, Limits::default().text_bytes);
    let utf8 = super::pick(
        &offered(&["text/plain", "text/plain;charset=utf-8"]),
        both(),
    )
    .unwrap();
    assert_eq!(utf8.mime, "text/plain;charset=utf-8");
    for old in ["UTF8_STRING", "STRING", "TEXT"] {
        assert_eq!(super::pick(&offered(&[old]), both()).unwrap().mime, old);
    }
}

#[test]
fn an_image_is_taken_when_there_is_no_text_and_png_is_the_best() {
    let pick = pick(&offered(&["image/jpeg", "image/png"]), both()).unwrap();
    assert_eq!((pick.mime.as_str(), pick.image), ("image/png", true));
    assert_eq!(pick.limit, Limits::default().image_bytes);
    assert_eq!(
        super::pick(&offered(&["image/webp"]), both()).unwrap().mime,
        "image/webp"
    );
}

#[test]
fn what_is_not_a_text_or_an_image_is_not_kept() {
    assert!(
        pick(
            &offered(&["application/x-thing", "text/html", "text/uri-list"]),
            both()
        )
        .is_none()
    );
    assert!(pick(&[], both()).is_none());
}

#[test]
fn a_secret_is_never_kept_whatever_else_comes_with_it() {
    let secret = offered(&["text/plain;charset=utf-8", SECRET_HINT]);
    assert!(pick(&secret, both()).is_none());
    assert_eq!(SECRET_HINT, "x-kde-passwordManagerHint");
}

#[test]
fn a_paused_history_and_images_that_are_off_read_nothing_of_it() {
    let paused = Reads::of(Limits::default(), true);
    assert!(pick(&offered(&["text/plain"]), paused).is_none());
    let no_images = Reads::of(
        Limits {
            images: false,
            ..Limits::default()
        },
        false,
    );
    assert!(pick(&offered(&["image/png"]), no_images).is_none());
    assert!(pick(&offered(&["text/plain"]), no_images).is_some());
}

#[test]
fn only_the_first_types_are_looked_at_and_a_long_one_is_not_a_type() {
    let mut many: Vec<String> = (0..MOST_TYPES).map(|n| format!("x/{n}")).collect();
    many.push("text/plain".into());
    assert!(pick(&many, both()).is_none());
    let long = "text/plain".to_owned() + &";".repeat(LONGEST_TYPE);
    assert!(pick(&[long], both()).is_none());
    assert_eq!((MOST_TYPES, LONGEST_TYPE), (64, 100));
}

#[test]
fn an_offer_keeps_at_most_the_most_types_and_none_that_is_too_long() {
    let mut types = Vec::new();
    for n in 0..MOST_TYPES + 10 {
        remember(&mut types, format!("x/{n}"));
    }
    assert_eq!(types.len(), MOST_TYPES);
    assert_eq!(types[MOST_TYPES - 1], format!("x/{}", MOST_TYPES - 1));
    let mut types = Vec::new();
    remember(&mut types, "a".repeat(LONGEST_TYPE));
    remember(&mut types, "a".repeat(LONGEST_TYPE + 1));
    assert_eq!(types.len(), 1);
}
