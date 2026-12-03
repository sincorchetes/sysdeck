use super::*;

#[test]
fn a_text_from_the_bus_is_cleaned_and_bounded() {
    assert_eq!(clean("tank"), "tank");
    assert_eq!(clean("a\u{1b}[2Jb"), "a?[2Jb");
    assert_eq!(clean(&"x".repeat(500)).len(), MAX_TEXT);
}

#[test]
fn only_a_variable_of_the_language_is_kept() {
    for good in [
        "LANG=en_US.UTF-8",
        "LC_TIME=es_ES.UTF-8",
        "LC_ALL=C",
        "LANGUAGE=es:en",
    ] {
        assert_eq!(variable(good).as_deref(), Some(good), "{good}");
    }
    let long = format!("LANG={}", "x".repeat(200));
    for bad in [
        "",
        "LANG",
        "PATH=/bin",
        "LC_=x",
        "LC_time=x",
        "LANG=a\nb",
        "lang=x",
        &long,
    ] {
        assert_eq!(variable(bad), None, "{bad:?}");
    }
}
