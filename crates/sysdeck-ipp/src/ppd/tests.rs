use super::*;
use crate::wire::Value;

fn group(name: &str) -> Group {
    Group::new(
        GroupKind::Printer,
        vec![
            Attribute::string("ppd-name", StringKind::Name, name),
            Attribute::string("ppd-make", StringKind::Text, "Acme"),
            Attribute::string("ppd-make-and-model", StringKind::Text, "Acme Laser\u{1b}9"),
            Attribute::string("ppd-natural-language", StringKind::NaturalLanguage, "en"),
            Attribute::string(
                "ppd-device-id",
                StringKind::Text,
                "MFG:Acme;MDL:Laser 9;CMD:PCL;",
            ),
        ],
    )
}

#[test]
fn good_names_are_accepted() {
    for name in [
        "everywhere",
        "drv:///sample.drv/generic.ppd",
        "lsb/usr/Acme/laser-9.ppd.gz",
        "a",
    ] {
        assert_eq!(PpdName::new(name).unwrap().as_str(), name);
    }
}

#[test]
fn bad_names_are_refused() {
    for name in [
        "",
        "a b",
        "a;b",
        "../etc/passwd",
        "a/../b",
        "a\nb",
        "a\"b",
        "ñ",
        &"a".repeat(256),
    ] {
        assert!(PpdName::new(name).is_err(), "{name:?}");
    }
    assert!(PpdName::new(&"a".repeat(255)).is_ok());
    assert!(PpdName::new("..a").is_ok());
}

#[test]
fn a_ppd_is_read_from_its_group_with_clean_texts() {
    let ppd = Ppd::from_group(&group("lsb/acme.ppd")).unwrap();
    assert_eq!(ppd.name.as_str(), "lsb/acme.ppd");
    assert_eq!(ppd.make.as_str(), "Acme");
    assert_eq!(ppd.make_and_model.as_str(), "Acme Laser\u{FFFD}9");
    assert_eq!(ppd.language.as_str(), "en");
    assert_eq!(ppd.device_id.as_str(), "MFG:Acme;MDL:Laser 9;CMD:PCL;");
}

#[test]
fn a_group_without_a_usable_name_is_skipped() {
    assert!(Ppd::from_group(&group("../x")).is_none());
    assert!(Ppd::from_group(&Group::new(GroupKind::Printer, vec![])).is_none());
    let numeric = Group::new(
        GroupKind::Printer,
        vec![Attribute::single("ppd-name", Value::Integer(3))],
    );
    assert!(Ppd::from_group(&numeric).is_none());
}

#[test]
fn missing_texts_are_empty() {
    let only_name = Group::new(
        GroupKind::Printer,
        vec![Attribute::string("ppd-name", StringKind::Name, "x.ppd")],
    );
    let ppd = Ppd::from_group(&only_name).unwrap();
    assert!(ppd.make.is_empty() && ppd.device_id.is_empty());
}
