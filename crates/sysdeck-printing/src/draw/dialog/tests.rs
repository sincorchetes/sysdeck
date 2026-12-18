use ratatui::{Terminal, backend::TestBackend};

use super::*;
use crate::discovery::samples;

fn screen(form: &Form) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(220, 14)).unwrap();
    terminal.draw(|f| draw(form, f, f.area())).unwrap();
    terminal.backend().to_string()
}

fn typed(form: &mut Form, field: Field, text: &str) {
    form.focus = field;
    text.chars().for_each(|c| form.type_char(c));
}

#[test]
fn the_manual_form_shows_every_row_and_the_default_port() {
    let form = Form::manual();
    let text = screen(&form);
    for word in [
        "Add a printer",
        "Connection",
        "< IPPS (encrypted) >",
        "Host or address",
        "Port",
        "631",
        "Queue or resource",
        "ipp/print",
        "Search installed drivers",
        "< driverless >",
        "Name",
        "Esc: close",
    ] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

fn panel_with_form() -> crate::panel::PrintingPanel {
    let backend: std::sync::Arc<dyn crate::backend::PrintBackend> =
        std::sync::Arc::new(crate::fixtures::Fake::with_jobs(vec![]));
    let mut panel = crate::panel::PrintingPanel::new(backend, || 0);
    panel.dialog = Some(Form::manual());
    panel
}

#[test]
fn the_form_leaves_the_line_of_the_footer_alone() {
    rust_i18n::set_locale("en-US");
    let mut panel = panel_with_form();
    panel.notice = Some(crate::notice::Notice {
        text: "FOOTER".into(),
        good: true,
    });
    let mut terminal = Terminal::new(TestBackend::new(100, 5)).unwrap();
    terminal
        .draw(|f| crate::draw::draw(&mut panel, f, f.area()))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let last: String = (0..100)
        .map(|x| buffer[(x, 4)].symbol().to_owned())
        .collect();
    assert!(last.contains("FOOTER"), "{last}");
}

#[test]
fn the_line_of_keys_is_muted() {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(220, 14)).unwrap();
    terminal
        .draw(|f| draw(&Form::manual(), f, f.area()))
        .unwrap();
    let buffer = terminal.backend().buffer().clone();
    let row = (0..14)
        .find(|y| {
            let line: String = (0..220)
                .map(|x| buffer[(x, *y)].symbol().to_owned())
                .collect();
            line.contains("Esc: close")
        })
        .unwrap();
    assert_eq!(buffer[(2, row)].fg, palette::muted());
}

#[test]
fn what_is_typed_is_shown_with_a_mark_on_the_row_that_has_the_keys() {
    let mut form = Form::manual();
    typed(&mut form, Field::Host, "printer.lan");
    let text = screen(&form);
    assert!(text.contains("printer.lan\u{258f}"), "{text}");
    form.focus = Field::Name;
    assert!(!screen(&form).contains("printer.lan\u{258f}"));
}

#[test]
fn a_connection_without_encryption_says_so() {
    let mut form = Form::manual();
    assert!(!screen(&form).contains("not encrypted"));
    for kind in [Kind::Socket, Kind::Lpd] {
        form.kind = kind;
        let text = screen(&form);
        assert!(text.contains("not encrypted"), "{kind:?}: {text}");
    }
    form.kind = Kind::Ipp;
    assert!(!screen(&form).contains("not encrypted"));
}

#[test]
fn a_refusal_says_which_field_was_wrong() {
    let mut form = Form::manual();
    for (refused, words) in [
        (Refused::Host, "host"),
        (Refused::Port, "port"),
        (Refused::Resource, "resource"),
        (Refused::Queue, "queue"),
        (Refused::Usb, "USB"),
        (Refused::Name, "name"),
    ] {
        form.refused = Some(refused);
        let text = screen(&form);
        assert!(text.contains(words), "{refused:?}: {text}");
    }
}

#[test]
fn a_found_printer_shows_its_address_and_no_rows_to_retype_it() {
    let form = Form::from_network(&samples::network()).unwrap();
    let text = screen(&form);
    assert!(text.contains("ipps://office.local:631/ipp/print"), "{text}");
    assert!(!text.contains("Host or address") && !text.contains("Connection"));
    assert!(!text.contains("not encrypted"));
}

#[test]
fn the_driver_row_shows_the_ppd_chosen_and_hostile_names_stay_text() {
    let mut form = Form::from_usb(&samples::usb()).unwrap();
    form.drivers = vec![
        Driver::Driverless,
        Driver::Installed(sysdeck_ipp::PpdName::new("lsb/usr/acme.ppd").unwrap()),
    ];
    form.driver = 1;
    assert!(screen(&form).contains("< lsb/usr/acme.ppd >"));
    let mut hostile = Form::manual();
    typed(&mut hostile, Field::Host, "h.lan");
    hostile.search = "\u{1b}]52;c;AAAA\u{7}".to_owned();
    assert!(!screen(&hostile).contains('\u{1b}'));
}
