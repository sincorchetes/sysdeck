mod common;

use common::*;
use sysdeck_ipp::{
    PpdQuery,
    limits::MAX_PPDS,
    wire::{Attribute, Group, GroupKind, StringKind, Value},
};

fn ppd_group(name: &str) -> Group {
    Group::new(
        GroupKind::Printer,
        vec![
            Attribute::string("ppd-name", StringKind::Name, name),
            Attribute::string("ppd-make-and-model", StringKind::Text, "Acme Laser 9"),
        ],
    )
}

#[test]
fn get_ppds_sends_its_own_operation_with_a_limit_and_no_filter_by_default() {
    let fake = serve(vec![ok(vec![ppd_group("a.ppd"), ppd_group("../b")])]);
    let ppds = fake.client().get_ppds(&PpdQuery::default()).unwrap();
    assert_eq!(ppds.len(), 1);
    assert_eq!(ppds[0].name.as_str(), "a.ppd");
    let seen = fake.finish();
    assert_eq!(seen[0].message.code, 0x400C);
    assert!(seen[0].head.starts_with("POST / HTTP/1.1\r\n"));
    assert_eq!(
        operation_value(&seen[0], "limit"),
        Some(Value::Integer(i32::try_from(MAX_PPDS).unwrap()))
    );
    assert!(operation_value(&seen[0], "ppd-make").is_none());
    assert!(operation_value(&seen[0], "ppd-device-id").is_none());
    assert!(keywords(&seen[0], "requested-attributes").contains(&"ppd-device-id".to_owned()));
}

#[test]
fn the_query_narrows_the_list_by_make_and_device_id() {
    let fake = serve(vec![ok(vec![])]);
    let query = PpdQuery {
        make: Some("Acme\u{1b}".into()),
        device_id: Some("MFG:Acme;MDL:L9;".into()),
    };
    fake.client().get_ppds(&query).unwrap();
    let seen = fake.finish();
    assert_eq!(texts(operation_value(&seen[0], "ppd-make")), "Acme\u{FFFD}");
    assert_eq!(
        texts(operation_value(&seen[0], "ppd-device-id")),
        "MFG:Acme;MDL:L9;"
    );
}

#[test]
fn the_list_is_cut_at_the_limit() {
    let groups = (0..MAX_PPDS + 50)
        .map(|n| ppd_group(&format!("p{n}.ppd")))
        .collect();
    let fake = serve(vec![ok(groups)]);
    let ppds = fake.client().get_ppds(&PpdQuery::default()).unwrap();
    assert_eq!(ppds.len(), MAX_PPDS);
}

#[test]
fn a_forbidden_answer_is_reported_as_needing_authorization() {
    let fake = serve(vec![Reply::Ipp(0x0401, vec![operation_group()])]);
    let error = fake.client().get_ppds(&PpdQuery::default()).unwrap_err();
    assert!(error.needs_authorization());
}
