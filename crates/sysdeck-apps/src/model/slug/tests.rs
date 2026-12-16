use super::*;
use crate::model::valid_transient_unit_name;

/// A character of the private-use area, which no table writes anything for. It is made from
/// its number and not written as an escape sequence, because the test of the icon font of
/// `sysdeck-canvas` reads every such sequence in the code, comments included, as an icon that
/// the font must draw.
fn private_use() -> String {
    char::from_u32(0xE000).map(String::from).unwrap_or_default()
}

#[test]
fn ascii_names_are_as_before() {
    assert_eq!(
        unit_slug("Mozilla Firefox (Nightly)!"),
        "mozilla-firefox-nightly"
    );
    assert_eq!(unit_slug("org.mozilla.firefox"), "org-mozilla-firefox");
    assert_eq!(unit_slug("   ---   "), "app");
    assert_eq!(unit_slug(""), "app");
    assert_eq!(unit_slug("--Blender--"), "blender");
}

#[test]
fn accents_are_dropped_and_the_letter_stays() {
    assert_eq!(unit_slug("Prueba gráfica"), "prueba-grafica");
    assert_eq!(unit_slug("Ñandú"), "nandu");
    assert_eq!(unit_slug("ÁÉÍÓÚ ÜÑ"), "aeiou-un");
    assert_eq!(unit_slug("Crème brûlée"), "creme-brulee");
    assert_eq!(unit_slug("Škoda Čeština"), "skoda-cestina");
    assert_eq!(unit_slug("Zażółć gęślą jaźń"), "zazolc-gesla-jazn");
}

#[test]
fn letters_with_a_plain_spelling_are_written_with_it() {
    assert_eq!(unit_slug("Straße"), "strasse");
    assert_eq!(unit_slug("STRAẞE"), "strasse");
    assert_eq!(unit_slug("Æther Œuvre"), "aether-oeuvre");
    assert_eq!(unit_slug("Łódź Øre Đạo"), "lodz-ore-dao");
    assert_eq!(unit_slug("Þór Ðe"), "thor-de");
    assert_eq!(unit_slug("Việt Nam"), "viet-nam");
    assert_eq!(unit_slug("Phở bò"), "pho-bo");
}

#[test]
fn a_mark_on_its_own_is_nothing_and_full_width_letters_are_plain_ones() {
    assert_eq!(unit_slug("gra\u{301}fica"), "grafica", "á in two pieces");
    assert_eq!(unit_slug("n\u{303}andu\u{301}"), "nandu");
    assert_eq!(unit_slug("ＦＩＲＥ ｆｏｘ １２"), "fire-fox-12");
    assert_eq!(unit_slug("\u{301}\u{301}"), "app", "marks alone");
}

#[test]
fn cyrillic_and_greek_are_romanized() {
    assert_eq!(unit_slug("Блокнот"), "bloknot");
    assert_eq!(unit_slug("Привет, мир!"), "privet-mir");
    assert_eq!(unit_slug("Щука Ёлка Їжак"), "shchuka-elka-izhak");
    assert_eq!(
        unit_slug("Съёмка объекта"),
        "semka-obekta",
        "the hard sign writes nothing and does not split the word"
    );
    assert_eq!(unit_slug("Љубав Њива Ћирилица"), "ljubav-njiva-cirilitsa");
    assert_eq!(unit_slug("Εφαρμογή 2"), "efarmogi-2");
    assert_eq!(unit_slug("Ελληνικά ΩΜΕΓΑ"), "ellinika-omega");
    assert_eq!(unit_slug("Ψάρι Θέμα Χαρτί"), "psari-thema-charti");
}

#[test]
fn symbols_punctuation_and_the_rest_are_separators_whatever_the_script() {
    assert_eq!(unit_slug("àâáäâçñ&!\"·$%&/()=?¿"), "aaaaacn");
    assert_eq!(
        unit_slug("¡Hola!¿Qué tal? (ñandú) · ç"),
        "hola-que-tal-nandu-c"
    );
    assert_eq!(unit_slug("a&b|c;d`e$(f)\\g'h\"i"), "a-b-c-d-e-f-g-h-i");
    assert_eq!(unit_slug("\"; rm -rf / #"), "rm-rf");
}

#[test]
fn chinese_japanese_and_korean_are_written_as_they_sound() {
    assert_eq!(unit_slug("深圳"), "shenzhen");
    assert_eq!(unit_slug("北京 Bar"), "beijing-bar");
    assert_eq!(unit_slug("Café 日本語 Bar"), "cafe-ribenyu-bar");
    assert_eq!(unit_slug("トヨタ"), "toyota", "kana");
    assert_eq!(unit_slug("메모장 2"), "memojang-2", "hangul");
    assert_eq!(unit_slug("한국어"), "hangugeo");
    // The same character is read once, as Chinese, so a Japanese reading is not what comes.
    assert_eq!(unit_slug("東京"), unit_slug("东京"));
}

#[test]
fn other_scripts_are_written_too_and_two_different_names_are_not_the_same() {
    assert_eq!(unit_slug("हिन्दी"), "hindi");
    assert_eq!(unit_slug("ไทย"), "aithy");
    assert_eq!(unit_slug("مفكرة"), "mfkrh", "consonants only, as in Arabic");
    assert_eq!(unit_slug("פנקס"), "fnks");
    assert_ne!(unit_slug("日本語"), unit_slug("中文"));
    assert_ne!(unit_slug("مفكرة"), unit_slug("פנקס"));
}

#[test]
fn symbols_are_written_by_their_name_when_they_have_one_and_the_rest_is_a_separator() {
    assert_eq!(unit_slug("🎮 Games"), "video-game-games");
    assert_eq!(unit_slug("👑"), "crown");
    assert_eq!(unit_slug("€ £ © ™"), "eur-gbp-c-tm");
    assert_eq!(unit_slug("a—b…c"), "a-b-c");
    assert_eq!(unit_slug("a\u{1f3fb}b"), "ab", "a skin tone writes nothing");
    assert_eq!(
        unit_slug(&format!("{}x", private_use())),
        "x",
        "a private-use character writes nothing"
    );
}

#[test]
fn a_name_that_writes_no_letter_at_all_is_app() {
    let private = private_use();
    for name in [
        "",
        "   ",
        "---",
        "&!\"·$%/()=?¿",
        "\u{301}\u{301}",
        private.as_str(),
        "→ ←",
    ] {
        assert_eq!(unit_slug(name), "app", "{name:?}");
    }
}

#[test]
fn it_is_bounded_even_when_a_letter_is_written_with_two() {
    assert_eq!(unit_slug(&"a".repeat(100)).len(), MAX_SLUG);
    let long = unit_slug(&"ß".repeat(100));
    assert_eq!(long.len(), MAX_SLUG);
    assert!(long.chars().all(|c| c == 's'));
    let cut_at_a_dash = unit_slug(&format!("{} b", "a".repeat(MAX_SLUG - 1)));
    assert_eq!(cut_at_a_dash, "a".repeat(MAX_SLUG - 1), "never ends in -");
}

#[test]
fn whatever_the_name_the_unit_it_makes_is_valid() {
    for name in [
        "Prueba gráfica",
        "日本語",
        "🎮",
        "Straße",
        "a/b\\c;d e\n",
        "\u{0}\u{7}x",
        "../../etc",
        &"ñ".repeat(200),
    ] {
        let unit = format!("app-sysdeck-{}-4242-1.service", unit_slug(name));
        assert!(valid_transient_unit_name(&unit), "{name:?} -> {unit}");
        assert!(unit.is_ascii());
    }
}

#[test]
fn an_apostrophe_typed_in_a_name_still_splits_it_and_one_that_stands_for_a_letter_does_not() {
    assert_eq!(unit_slug("Joe's App"), "joe-s-app");
    assert_eq!(unit_slug("l'été"), "l-ete");
    assert_eq!(unit_slug("объём"), "obem");
    assert_eq!(unit_slug("подъезд"), "podezd");
    assert_eq!(unit_slug("мышь день"), "mysh-den");
}
