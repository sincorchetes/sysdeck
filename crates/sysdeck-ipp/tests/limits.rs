//! The arguments of the typed calls at exactly their limits: they pass the checks, and then
//! fail only because there is no socket.

mod common;

use common::*;
use sysdeck_ipp::{Client, Error, MimeType};

#[test]
fn a_document_of_exactly_eight_mebibytes_is_not_refused_for_its_size() {
    let client = Client::at("/nonexistent/never");
    let text = MimeType::new("text/plain").unwrap();
    let document = vec![b'x'; 8 * 1024 * 1024];
    assert_eq!(
        client.print_job(&name("hp"), &document, &text, "x"),
        Err(Error::NotRunning)
    );
}

#[test]
fn printer_attributes_accepts_between_one_and_sixty_four_names() {
    let client = Client::at("/nonexistent/never");
    let names = ["printer-info"; 64];
    assert_eq!(
        client.printer_attributes(&name("hp"), &names),
        Err(Error::NotRunning)
    );
    assert_eq!(
        client.printer_attributes(&name("hp"), &names[..1]),
        Err(Error::NotRunning)
    );
}
