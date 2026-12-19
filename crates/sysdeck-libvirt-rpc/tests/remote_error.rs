use sysdeck_libvirt_rpc::{Error, RemoteError, xdr::Writer};

fn full(message: Option<&str>) -> Vec<u8> {
    let mut out = Writer::new();
    out.i32(42).i32(10);
    match message {
        Some(text) => out.u32(1).string("m", text, 4096).unwrap(),
        None => out.u32(0),
    };
    out.i32(2);
    out.u32(1)
        .string("n", "vm", 64)
        .unwrap()
        .fixed(&[7; 16])
        .i32(5);
    out.u32(1).string("s", "one", 64).unwrap();
    out.u32(0);
    out.u32(1).string("s", "three", 64).unwrap();
    out.i32(-1).i32(-2);
    out.u32(1).string("n", "net", 64).unwrap().fixed(&[8; 16]);
    out.into_bytes()
}

#[test]
fn every_field_is_read_and_the_useful_ones_kept() {
    let error = RemoteError::decode(&full(Some("domain not found"))).unwrap();
    assert_eq!(
        error,
        RemoteError {
            code: 42,
            domain: 10,
            message: "domain not found".into()
        }
    );
}

#[test]
fn a_missing_text_is_empty_and_control_characters_do_not_reach_the_screen() {
    assert_eq!(RemoteError::decode(&full(None)).unwrap().message, "");
    let nasty = RemoteError::decode(&full(Some("a\x1b[31mb\tc"))).unwrap();
    assert_eq!(nasty.message, "a?[31mb?c");
}

#[test]
fn the_text_is_bounded_and_nothing_may_follow() {
    let long = "x".repeat(4097);
    let mut out = Writer::new();
    out.i32(1).i32(1).u32(1);
    assert!(out.string("m", &long, 8192).is_ok());
    assert!(matches!(
        RemoteError::decode(&out.into_bytes()),
        Err(Error::TooLong { max: 4096, .. })
    ));
    let mut bytes = full(Some("x"));
    bytes.extend_from_slice(&[0; 4]);
    assert_eq!(RemoteError::decode(&bytes), Err(Error::TrailingBytes(4)));
    assert_eq!(RemoteError::decode(&[0; 6]), Err(Error::Truncated));
}
