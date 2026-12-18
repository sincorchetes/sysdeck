use super::*;
use crate::fixtures::printer;

#[test]
fn the_page_is_a_single_pdf_page_with_the_data_sheet() {
    rust_i18n::set_locale("en-US");
    let made = printer("hp");
    let file = pdf(&Facts {
        printer: &made,
        is_default: false,
        extra: &[],
        when: 0,
        version: env!("CARGO_PKG_VERSION"),
    });
    let text = String::from_utf8(file).unwrap();
    assert!(text.starts_with("%PDF-1.4\n"));
    assert!(text.contains("(sysdeck test page)"));
    assert!(text.contains("(Printer: hp)"));
    assert!(text.contains("(Model: Acme LaserJet)"));
    assert!(text.contains("(Firmware: not reported)"));
    assert_eq!(text.matches("/Type /Page ").count(), 1);
}

#[test]
fn the_job_has_a_fixed_name() {
    assert_eq!(JOB_NAME, "sysdeck test page");
}
