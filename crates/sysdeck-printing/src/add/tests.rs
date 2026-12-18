use sysdeck_ipp::{PpdName, SafeText};

use super::*;
use crate::discovery::samples;

fn ppd(name: &str) -> Ppd {
    Ppd {
        name: PpdName::new(name).unwrap(),
        make: SafeText::new("Acme", 255),
        make_and_model: SafeText::new("Acme Laser", 255),
        language: SafeText::new("en", 255),
        device_id: SafeText::new("", 255),
    }
}

fn typed(form: &mut Form, field: Field, text: &str) {
    form.focus = field;
    for c in text.chars() {
        form.type_char(c);
    }
}

fn manual_with(host: &str, name: &str) -> Form {
    let mut form = Form::manual();
    typed(&mut form, Field::Host, host);
    typed(&mut form, Field::Name, name);
    form
}

#[test]
fn a_manual_form_builds_the_uri_that_it_shows() {
    let mut form = manual_with("printer.lan", "office");
    form.stage().unwrap();
    let staged = form.staged.clone().unwrap();
    assert_eq!(staged.uri.as_str(), "ipps://printer.lan:631/ipp/print");
    assert_eq!(staged.uri, form.uri().unwrap());
    assert_eq!(staged.name.as_str(), "office");
    assert_eq!(staged.driver, Driver::Driverless);
}

#[test]
fn what_cannot_be_validated_is_refused_and_nothing_is_staged() {
    for (host, name, why) in [
        ("a@b", "office", Refused::Host),
        ("", "office", Refused::Host),
        ("h.lan", "", Refused::Name),
        ("h.lan", "bad name", Refused::Name),
        ("h.lan", "a/b", Refused::Name),
    ] {
        let mut form = manual_with(host, name);
        assert_eq!(form.stage(), Err(why), "{host:?} {name:?}");
        assert!(form.staged.is_none());
        assert_eq!(form.refused, Some(why));
    }
    let mut form = manual_with("h.lan", "x");
    typed(&mut form, Field::Port, "0");
    assert_eq!(form.stage(), Err(Refused::Port));
}

#[test]
fn a_change_after_staging_withdraws_it() {
    let mut form = manual_with("h.lan", "x");
    form.stage().unwrap();
    form.type_char('y');
    assert!(form.staged.is_none());
    form.stage().unwrap();
    form.backspace();
    assert!(form.staged.is_none());
    form.stage().unwrap();
    form.next();
    assert!(form.staged.is_none());
    form.stage().unwrap();
    form.choose(1);
    assert!(form.staged.is_none());
}

#[test]
fn text_is_bounded_and_controls_are_not_typed() {
    let mut form = Form::manual();
    typed(&mut form, Field::Host, &"a".repeat(300));
    assert_eq!(form.host.len(), 253);
    typed(&mut form, Field::Port, "1234567");
    assert_eq!(form.port, "12345");
    typed(&mut form, Field::Name, "a\nb\u{1b}c\0");
    assert_eq!(form.name, "abc");
    form.focus = Field::Connection;
    form.type_char('x');
    form.backspace();
    assert_eq!(
        (form.host.len(), form.port.as_str(), form.name.as_str()),
        (253, "12345", "abc")
    );
    form.focus = Field::Name;
    form.backspace();
    assert_eq!(form.name, "ab");
}

#[test]
fn left_and_right_cycle_the_kind_and_the_driver() {
    let mut form = Form::manual();
    assert_eq!(form.kind, Kind::Ipps);
    form.choose(1);
    assert_eq!(form.kind, Kind::Ipp);
    form.choose(-1);
    form.choose(-1);
    assert_eq!(form.kind, Kind::Lpd, "it wraps round");
    form.choose(1);
    assert_eq!(form.kind, Kind::Ipps);
    form.focus = Field::Driver;
    form.choose(1);
    assert_eq!(form.driver, 0, "driverless is the only one");
    form.set_drivers(&[ppd("a.ppd"), ppd("b.ppd")]);
    assert_eq!((form.drivers.len(), form.driver), (3, 1));
    form.choose(1);
    form.choose(1);
    assert_eq!(form.driver, 0);
    form.choose(-1);
    assert_eq!(form.driver, 2);
    form.focus = Field::Host;
    form.choose(1);
    assert_eq!((form.kind, form.driver), (Kind::Ipps, 2));
}

#[test]
fn the_keys_move_between_the_rows_and_stop_at_the_ends() {
    let mut form = Form::manual();
    form.previous();
    assert_eq!(form.focus, Field::Connection);
    for _ in 0..20 {
        form.next();
    }
    assert_eq!(form.focus, Field::Name);
    form.previous();
    assert_eq!(form.focus, Field::Driver);
}

#[test]
fn a_staged_ppd_is_the_one_chosen() {
    let mut form = manual_with("h.lan", "x");
    form.set_drivers(&[ppd("lsb/a.ppd")]);
    form.stage().unwrap();
    assert_eq!(
        form.staged.clone().unwrap().driver,
        Driver::Installed(PpdName::new("lsb/a.ppd").unwrap())
    );
    form.set_drivers(&[]);
    assert_eq!((form.drivers.len(), form.driver), (1, 0));
}

#[test]
fn a_network_printer_is_chosen_by_identity_and_its_address_is_not_retyped() {
    let form = Form::from_network(&samples::network()).unwrap();
    assert_eq!(
        form.fixed.as_ref().unwrap().as_str(),
        "ipps://office.local:631/ipp/print"
    );
    assert_eq!(form.fields(), [Field::Search, Field::Driver, Field::Name]);
    assert_eq!(form.focus, Field::Driver);
    assert_eq!(form.name, "Office");
    let mut form = form;
    form.stage().unwrap();
    assert_eq!(
        form.staged.unwrap().uri.as_str(),
        "ipps://office.local:631/ipp/print"
    );
}

#[test]
fn a_network_printer_without_a_usable_address_or_of_type_lpd_makes_no_form() {
    let mut lpd = samples::network();
    lpd.kind = ServiceKind::Lpd;
    assert!(Form::from_network(&lpd).is_none());
    let mut nowhere = samples::network();
    nowhere.host = None;
    nowhere.address = None;
    assert!(Form::from_network(&nowhere).is_none());
    let mut by_address = samples::network();
    by_address.host = None;
    let form = Form::from_network(&by_address).unwrap();
    assert_eq!(
        form.fixed.unwrap().as_str(),
        "ipps://192.168.1.20:631/ipp/print"
    );
    let mut plain = samples::network();
    plain.kind = ServiceKind::Ipp;
    plain.resource = None;
    let form = Form::from_network(&plain).unwrap();
    assert_eq!(
        form.fixed.unwrap().as_str(),
        "ipp://office.local:631/ipp/print"
    );
}

#[test]
fn a_usb_printer_gets_the_uri_cupsd_gives_it() {
    let form = Form::from_usb(&samples::usb()).unwrap();
    assert_eq!(
        form.fixed.as_ref().unwrap().as_str(),
        "usb://HP/LaserJet%201020?serial=ABC123"
    );
    assert_eq!(form.device_id.as_deref(), Some("MFG:HP;MDL:LaserJet 1020;"));
    assert_eq!(form.name, "LaserJet_1020");
    let mut hostile = samples::usb();
    hostile.manufacturer = Some(SafeText::new("HP/../x", 120));
    hostile.device_id = None;
    assert!(Form::from_usb(&hostile).is_none());
    let mut nameless = samples::usb();
    nameless.manufacturer = None;
    nameless.product = None;
    nameless.device_id = None;
    assert!(Form::from_usb(&nameless).is_none());
}

#[test]
fn names_are_made_from_free_text() {
    assert_eq!(suggest_name("HP LaserJet 1020"), "HP_LaserJet_1020");
    assert_eq!(suggest_name("  Office!  "), "Office");
    assert_eq!(suggest_name("a.b-c"), "a.b-c");
    assert_eq!(suggest_name("日本語"), "");
    assert_eq!(suggest_name(&"a".repeat(300)).len(), 127);
    assert!(PrinterName::new(&suggest_name("Ünï cöde / x")).is_ok());
}
