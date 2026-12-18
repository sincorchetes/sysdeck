mod common;

use common::*;
use sysdeck_ipp::{
    Error, PrinterState,
    wire::{Attribute, Group, GroupKind, StringKind, Value},
};

#[test]
fn every_request_starts_with_the_charset_and_the_language() {
    let fake = serve(vec![ok(vec![])]);
    fake.client().get_printers().unwrap();
    let seen = fake.finish();
    let names: Vec<_> = seen[0].message.groups[0]
        .attributes
        .iter()
        .take(2)
        .map(|a| a.name.as_str())
        .collect();
    assert_eq!(names, ["attributes-charset", "attributes-natural-language"]);
    assert_eq!(seen[0].message.version, (1, 1));
}

#[test]
fn get_printers_asks_for_what_it_reads_and_skips_unusable_names() {
    let fake = serve(vec![ok(vec![
        printer_group("hp"),
        printer_group("bad name"),
        printer_group("brother"),
    ])]);
    let printers = fake.client().get_printers().unwrap();
    assert_eq!(
        printers.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["hp", "brother"]
    );
    assert_eq!(printers[0].state, PrinterState::Idle);
    assert!(printers[0].accepting_jobs);
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST / HTTP/1.1\r\n"));
    assert!(seen[0].head.contains("Content-Type: application/ipp\r\n"));
    assert_eq!(seen[0].message.code, 0x4002);
    assert!(keywords(&seen[0], "requested-attributes").contains(&"printer-state".to_owned()));
    assert_eq!(
        operation_value(&seen[0], "limit"),
        Some(Value::Integer(500))
    );
}

#[test]
fn get_classes_uses_its_own_operation() {
    let fake = serve(vec![ok(vec![printer_group("team")])]);
    assert_eq!(fake.client().get_classes().unwrap().len(), 1);
    assert_eq!(fake.finish()[0].message.code, 0x4005);
}

#[test]
fn get_default_uses_its_own_operation_and_reads_one_printer() {
    let fake = serve(vec![ok(vec![printer_group("hp")])]);
    assert_eq!(fake.client().get_default().unwrap().name.as_str(), "hp");
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST / HTTP/1.1\r\n"));
    assert_eq!(seen[0].message.code, 0x4001);
    assert!(keywords(&seen[0], "requested-attributes").contains(&"printer-state".to_owned()));
}

#[test]
fn an_answer_without_a_default_is_malformed() {
    let fake = serve(vec![ok(vec![])]);
    assert_eq!(
        fake.client().get_default(),
        Err(Error::Malformed("printer"))
    );
}

#[test]
fn only_so_many_printers_are_kept() {
    let groups = (0..600).map(|i| printer_group(&format!("p{i}"))).collect();
    let fake = serve(vec![ok(groups)]);
    assert_eq!(fake.client().get_printers().unwrap().len(), 500);
}

#[test]
fn get_printer_goes_to_the_resource_of_the_printer() {
    let fake = serve(vec![ok(vec![printer_group("hp")])]);
    let printer = fake.client().get_printer(&name("hp")).unwrap();
    assert_eq!(printer.name.as_str(), "hp");
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST /printers/hp HTTP/1.1\r\n"));
    assert_eq!(seen[0].message.code, 0x000B);
    assert_eq!(
        texts(operation_value(&seen[0], "printer-uri")),
        "ipp://localhost/printers/hp"
    );
}

#[test]
fn an_answer_without_the_printer_is_malformed() {
    let fake = serve(vec![ok(vec![])]);
    assert_eq!(
        fake.client().get_printer(&name("hp")),
        Err(Error::Malformed("printer"))
    );
}

#[test]
fn printer_attributes_come_back_as_the_printer_sent_them() {
    let group = Group::new(
        GroupKind::Printer,
        vec![
            Attribute::keywords("document-format-supported", &["application/pdf"]),
            Attribute::integer("n", 1),
        ],
    );
    let fake = serve(vec![ok(vec![group])]);
    let attributes = fake
        .client()
        .printer_attributes(&name("hp"), &["document-format-supported", "n"])
        .unwrap();
    assert_eq!(attributes.len(), 2);
    let seen = fake.finish();
    assert_eq!(
        keywords(&seen[0], "requested-attributes"),
        ["document-format-supported", "n"]
    );
}

#[test]
fn printer_attributes_refuses_an_empty_or_huge_list_without_connecting() {
    let client = sysdeck_ipp::Client::at("/nonexistent/never");
    assert_eq!(
        client.printer_attributes(&name("hp"), &[]),
        Err(Error::Invalid("requested attributes"))
    );
    let many = ["a"; 65];
    assert_eq!(
        client.printer_attributes(&name("hp"), &many),
        Err(Error::Invalid("requested attributes"))
    );
}

#[test]
fn request_ids_grow_with_each_call() {
    let fake = serve(vec![ok(vec![]), ok(vec![])]);
    let client = fake.client();
    client.get_printers().unwrap();
    client.get_printers().unwrap();
    let ids: Vec<_> = fake.finish().iter().map(|s| s.message.request_id).collect();
    assert_eq!(ids, [1, 2]);
}

#[test]
fn texts_of_the_answer_are_sanitized() {
    let group = Group::new(
        GroupKind::Printer,
        vec![
            Attribute::string("printer-name", StringKind::Name, "hp"),
            Attribute::string("printer-info", StringKind::Text, "\u{1b}]52;c;Zm9v\u{7}"),
        ],
    );
    let fake = serve(vec![ok(vec![group])]);
    let printer = fake.client().get_printer(&name("hp")).unwrap();
    assert!(!printer.info.as_str().chars().any(char::is_control));
}
