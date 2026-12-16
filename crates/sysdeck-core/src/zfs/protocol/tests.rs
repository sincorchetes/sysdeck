use super::*;
use crate::zfs::Kind;

#[test]
fn a_request_is_written_and_read_back() {
    let requests = [
        Request::List,
        Request::CreatePool {
            name: "tank".into(),
            kind: Kind::Mirror,
            devices: vec!["/dev/sdb".into(), "/dev/sdc".into()],
        },
        Request::DestroySnapshot {
            name: "tank/a@b".into(),
            guid: "42".into(),
        },
    ];
    for request in requests {
        assert_eq!(decode(&encode(&request)), Some(request));
    }
}

#[test]
fn what_is_not_a_request_is_not_read() {
    for line in [
        "",
        "\n",
        "list",
        "list\textra\n",
        "export\t-r\t1\n",
        "destroy-dataset\ttank\t1\n",
        "scrub\ttank\n",
        "list\n\n",
    ] {
        assert_eq!(decode(line), None, "{line:?}");
    }
}

#[test]
fn the_reply_is_the_lines_or_one_line_of_reason() {
    let lines = vec!["pool\ta".to_owned(), "dataset\tb".to_owned()];
    assert_eq!(decode_reply(&encode_reply(&Ok(lines.clone()))), Ok(lines));
    assert_eq!(decode_reply(&encode_reply(&Ok(vec![]))), Ok(vec![]));
    let said = decode_reply(&encode_reply(&Err("cannot\ncreate\u{7}".into())));
    assert_eq!(said, Err("cannot create".into()));
    assert!(decode_reply("").unwrap_err().contains("no answer"));
    assert!(decode_reply("boom\n").unwrap_err().contains("no answer"));
}

#[test]
fn the_reply_is_bounded() {
    let many = "x\n".repeat(MAX_LINES + 50);
    assert_eq!(
        decode_reply(&format!("ok\n{many}")).unwrap().len(),
        MAX_LINES
    );
    let long = "e".repeat(MAX_REASON * 2);
    assert_eq!(
        decode_reply(&format!("error\t{long}\n")).unwrap_err().len(),
        MAX_REASON
    );
}
