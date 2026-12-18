mod common;

use common::*;
use sysdeck_ipp::{
    Error, MimeType,
    wire::{Attribute, Group, GroupKind},
};

#[test]
fn print_job_sends_the_document_after_the_attributes() {
    let job = Group::new(GroupKind::Job, vec![Attribute::integer("job-id", 77)]);
    let fake = serve(vec![ok(vec![job])]);
    let pdf = MimeType::new("application/pdf").unwrap();
    let job_id = fake
        .client()
        .print_job(&name("hp"), b"%PDF-1.4 test", &pdf, "Test page")
        .unwrap();
    assert_eq!(job_id.get(), 77);
    let seen = fake.finish();
    assert!(seen[0].head.starts_with("POST /printers/hp HTTP/1.1\r\n"));
    assert_eq!(seen[0].message.code, 0x0002);
    assert_eq!(seen[0].message.data, b"%PDF-1.4 test");
    assert_eq!(texts(operation_value(&seen[0], "job-name")), "Test page");
    assert_eq!(
        texts(operation_value(&seen[0], "document-format")),
        "application/pdf"
    );
    assert_eq!(
        texts(operation_value(&seen[0], "printer-uri")),
        "ipp://localhost/printers/hp"
    );
}

#[test]
fn print_job_cleans_the_name_of_the_job_and_of_the_user() {
    let job = Group::new(GroupKind::Job, vec![Attribute::integer("job-id", 1)]);
    let fake = serve(vec![ok(vec![job])]);
    let client = fake.client().acting_as("eve\u{1b}[31m\0");
    let long_name = format!("\u{1b}]52;c;x\u{7}{}", "ñ".repeat(300));
    client
        .print_job(
            &name("hp"),
            b"x",
            &MimeType::new("text/plain").unwrap(),
            &long_name,
        )
        .unwrap();
    let seen = fake.finish();
    let sent = texts(operation_value(&seen[0], "job-name"));
    assert!(
        sent.len() <= 255 && !sent.chars().any(char::is_control),
        "{sent:?}"
    );
    assert!(sent.starts_with("\u{FFFD}]52;c;x\u{FFFD}"));
    assert_eq!(
        texts(operation_value(&seen[0], "requesting-user-name")),
        "eve\u{FFFD}[31m\u{FFFD}"
    );
}

#[test]
fn print_job_refuses_an_empty_or_oversized_document_without_connecting() {
    let client = sysdeck_ipp::Client::at("/nonexistent/never");
    let text = MimeType::new("text/plain").unwrap();
    assert_eq!(
        client.print_job(&name("hp"), b"", &text, "x"),
        Err(Error::Invalid("document size"))
    );
    let big = vec![0u8; 8 * 1024 * 1024 + 1];
    assert_eq!(
        client.print_job(&name("hp"), &big, &text, "x"),
        Err(Error::Invalid("document size"))
    );
}

#[test]
fn print_job_without_a_job_id_in_the_answer_is_malformed() {
    let bad = Group::new(GroupKind::Job, vec![Attribute::integer("job-id", 0)]);
    let fake = serve(vec![ok(vec![]), ok(vec![bad])]);
    let client = fake.client();
    let text = MimeType::new("text/plain").unwrap();
    assert_eq!(
        client.print_job(&name("hp"), b"x", &text, "x"),
        Err(Error::Malformed("job-id"))
    );
    assert_eq!(
        client.print_job(&name("hp"), b"x", &text, "x"),
        Err(Error::Malformed("job-id"))
    );
}
