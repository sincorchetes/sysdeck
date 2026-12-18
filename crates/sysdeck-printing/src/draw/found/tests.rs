use std::sync::Arc;

use ratatui::{Terminal, backend::TestBackend, style::Color};
use sysdeck_panel::PanelView;

use super::*;
use crate::{
    backend::{PrintBackend, Printers},
    discovery::{
        Discovery, Found,
        samples::{Fixed, found, network, usb},
    },
    fixtures::{Fake, printer},
    work::Reply,
};

fn panel(found: Option<Found>) -> PrintingPanel {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let discovery: Arc<dyn Discovery> = Arc::new(Fixed::new(Found::default()));
    let mut panel = PrintingPanel::new(backend, || 0).with_discovery(discovery);
    panel.apply(Box::new(Reply::Printers(Ok(Printers {
        list: vec![printer("hp")],
        default: None,
    }))));
    panel.apply(Box::new(Reply::Jobs(Ok(vec![]))));
    if let Some(found) = found {
        panel.apply(Box::new(Reply::Found(found)));
    }
    panel
}

fn screen(panel: &mut PrintingPanel, height: u16) -> String {
    rust_i18n::set_locale("en-US");
    let mut terminal = Terminal::new(TestBackend::new(200, height)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    terminal.backend().to_string()
}

#[test]
fn without_discovery_there_is_no_section() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Found(found())));
    assert_eq!(rows(&panel), 0);
    let text = screen(&mut panel, 10);
    assert!(!text.contains("Discovered"), "{text}");
}

#[test]
fn before_the_first_look_it_says_it_is_looking() {
    let mut panel = panel(None);
    assert_eq!(rows(&panel), 2);
    let text = screen(&mut panel, 10);
    assert!(text.contains("Discovered, not added"), "{text}");
    assert!(text.contains("Looking for printers"), "{text}");
}

#[test]
fn a_look_that_found_nothing_says_so() {
    let mut panel = panel(Some(Found {
        usb: vec![],
        network: Some(vec![]),
    }));
    let text = screen(&mut panel, 10);
    assert!(text.contains("Nothing new was found"), "{text}");
    assert!(!text.contains("Avahi is not running"), "{text}");
    assert!(!text.contains("Looking"), "{text}");
}

#[test]
fn without_avahi_the_title_says_that_the_network_is_not_searched() {
    let mut panel = panel(Some(Found {
        usb: vec![usb()],
        network: None,
    }));
    let text = screen(&mut panel, 10);
    assert!(
        text.contains("Avahi is not running, so network printers are not searched"),
        "{text}"
    );
    assert!(
        text.contains("HP LaserJet 1020") || text.contains("HP"),
        "{text}"
    );
}

#[test]
fn a_usb_printer_shows_make_ids_serial_device_file_and_id() {
    let mut panel = panel(Some(Found {
        usb: vec![usb()],
        network: Some(vec![]),
    }));
    let text = screen(&mut panel, 10);
    for wanted in [
        "USB",
        "HP LaserJet 1020",
        "03f0:012a",
        "serial ABC123",
        "/dev/bus/usb/001/006",
        "MFG:HP;MDL:LaserJet 1020;",
    ] {
        assert!(text.contains(wanted), "{wanted} in\n{text}");
    }
}

#[test]
fn a_usb_printer_with_no_serial_and_no_device_file_does_not_say_so() {
    let mut bare = usb();
    bare.serial = None;
    bare.bus_path = None;
    bare.device_id = None;
    let text = usb_text(&bare);
    assert_eq!(text, "HP LaserJet 1020 · 03f0:012a");
    assert!(!usb_text(&bare).contains("serial"));
}

#[test]
fn a_network_printer_shows_model_host_port_resource_address_and_abilities() {
    let mut panel = panel(Some(found()));
    let text = screen(&mut panel, 12);
    for wanted in [
        "IPPS",
        "Acme LaserJet 4000",
        "office.local:631/ipp/print",
        "192.168.1.20",
        "driverless",
        "color",
        "Second floor",
    ] {
        assert!(text.contains(wanted), "{wanted} in\n{text}");
    }
    assert!(!text.contains("duplex"), "it says duplex=F: {text}");
}

#[test]
fn a_network_printer_without_a_model_is_named_by_its_service_and_without_a_host_by_its_address() {
    let mut bare = network();
    bare.model = sysdeck_ipp::SafeText::default();
    bare.host = None;
    bare.resource = None;
    bare.driverless = false;
    bare.color = None;
    bare.note = sysdeck_ipp::SafeText::default();
    assert_eq!(
        network_text(&bare),
        "Office · 192.168.1.20:631/ · 192.168.1.20"
    );
    bare.address = None;
    assert_eq!(network_text(&bare), "Office");
}

#[test]
fn lpd_is_listed_as_not_supported_and_ipp_by_its_name() {
    let mut lpd = network();
    lpd.kind = ServiceKind::Lpd;
    let mut ipp = network();
    ipp.kind = ServiceKind::Ipp;
    let mut panel = panel(Some(Found {
        usb: vec![],
        network: Some(vec![lpd, ipp]),
    }));
    let text = screen(&mut panel, 12);
    assert!(text.contains("LPD (not supported)"), "{text}");
    assert!(text.contains(" IPP "), "{text}");
}

#[test]
fn a_found_printer_that_is_already_a_queue_is_not_shown() {
    let mut panel = panel(Some(Found {
        usb: vec![],
        network: Some(vec![network()]),
    }));
    let mut queue = printer("office");
    queue.device_uri = Some(sysdeck_ipp::Uri::new("ipps://office.local/ipp/print").unwrap());
    panel.apply(Box::new(Reply::Printers(Ok(Printers {
        list: vec![queue],
        default: None,
    }))));
    let text = screen(&mut panel, 12);
    assert!(text.contains("Nothing new was found"), "{text}");
    assert!(!text.contains("Acme LaserJet 4000"), "{text}");
}

#[test]
fn the_section_is_at_most_five_rows_and_the_chosen_row_is_marked_only_when_it_has_the_keys() {
    let many = Found {
        usb: (0..8).map(|_| usb()).collect(),
        network: Some(vec![]),
    };
    let mut panel = panel(Some(many));
    assert_eq!(rows(&panel), 6);
    panel.section = Section::Found;
    panel.found_cursor = 7;
    let backend = TestBackend::new(200, 16);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let marked = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .filter(|cell| cell.bg == sysdeck_panel::palette::surface())
        .count();
    assert!(marked >= 100, "one full row is highlighted: {marked}");
    panel.section = Section::Jobs;
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let unmarked = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .filter(|cell| cell.bg == sysdeck_panel::palette::surface())
        .count();
    assert_eq!(unmarked, 0);
    assert_ne!(sysdeck_panel::palette::surface(), Color::Reset);
}

#[test]
fn only_the_chosen_row_of_what_was_found_is_marked() {
    let found = Found {
        usb: vec![usb(), usb(), usb()],
        network: Some(vec![]),
    };
    let mut panel = panel(Some(found));
    panel.section = Section::Found;
    panel.found_cursor = 1;
    let mut terminal = Terminal::new(TestBackend::new(200, 16)).unwrap();
    terminal.draw(|f| panel.draw(f, f.area())).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let marked: std::collections::BTreeSet<u16> = (0..buffer.area.height)
        .filter(|y| {
            (0..buffer.area.width).any(|x| buffer[(x, *y)].bg == sysdeck_panel::palette::surface())
        })
        .collect();
    assert_eq!(marked.len(), 1, "one row: {marked:?}");
}

#[test]
fn escape_sequences_in_what_was_found_never_reach_the_screen() {
    let mut hostile = network();
    hostile.model = sysdeck_ipp::SafeText::new("Evil\u{1b}]52;c;AA\u{7}", 120);
    let mut panel = panel(Some(Found {
        usb: vec![],
        network: Some(vec![hostile]),
    }));
    let text = screen(&mut panel, 12);
    assert!(
        !text.contains('\u{1b}') && !text.contains('\u{7}'),
        "{text:?}"
    );
    assert!(text.contains("Evil"));
}

#[test]
fn without_discovery_the_queue_gets_every_line_that_is_left() {
    let backend: Arc<dyn PrintBackend> = Arc::new(Fake::with_jobs(vec![]));
    let mut panel = PrintingPanel::new(backend, || 0);
    panel.apply(Box::new(Reply::Printers(Ok(Printers {
        list: vec![printer("hp")],
        default: None,
    }))));
    let queue = (1..=4).map(|n| crate::fixtures::job(n, sysdeck_ipp::JobState::Pending));
    panel.apply(Box::new(Reply::Jobs(Ok(queue.collect()))));
    let text = screen(&mut panel, 8);
    assert_eq!(text.matches("report.pdf").count(), 4, "{text}");
}
