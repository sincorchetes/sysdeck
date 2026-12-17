use super::super::*;
use crate::{
    wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_KEY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ},
    zfs::Class,
};

fn parse(fields: &[&str]) -> Result<Request, Invalid> {
    Request::from_fields(fields)
}

const SECRET: &str = "correct horse";

#[test]
fn the_passphrase_goes_to_the_standard_input_and_never_to_an_argument() {
    let made = parse(&["create-encrypted", "tank/a", SECRET]).unwrap();
    let command = made.command().unwrap();
    assert_eq!(
        command.args.join(" "),
        "create -u -o encryption=aes-256-gcm -o keyformat=passphrase -o keylocation=prompt tank/a"
    );
    assert_eq!(command.stdin.as_ref().map(|p| p.expose()), Some(SECRET));
    let loading = parse(&["load-key", "tank/a", "5", SECRET]).unwrap();
    let loaded = loading.command().unwrap();
    assert_eq!(loaded.args, ["load-key", "tank/a"]);
    assert_eq!(loaded.stdin.as_ref().map(|p| p.expose()), Some(SECRET));
    let unloaded = parse(&["unload-key", "tank/a", "5"])
        .unwrap()
        .command()
        .unwrap();
    assert_eq!(
        (unloaded.args.join(" "), unloaded.stdin),
        ("unload-key tank/a".to_owned(), None)
    );
    for command in [command, loaded] {
        assert!(!command.args.iter().any(|a| a.contains(SECRET)));
    }
}

#[test]
fn what_is_written_for_people_never_has_the_passphrase_and_what_goes_on_the_wire_does() {
    for fields in [
        ["create-encrypted", "tank/a", SECRET].as_slice(),
        ["load-key", "tank/a", "5", SECRET].as_slice(),
    ] {
        let request = parse(fields).unwrap();
        assert!(
            !request.describe().contains(SECRET),
            "{}",
            request.describe()
        );
        assert!(request.describe().contains("<hidden>"));
        assert!(!format!("{request:?}").contains(SECRET));
        assert_eq!(request.fields(), fields);
    }
}

#[test]
fn a_passphrase_that_zfs_would_not_take_is_refused_and_so_is_a_key_for_what_is_not_a_dataset() {
    assert_eq!(
        parse(&["create-encrypted", "tank/a", "short"]),
        Err(Invalid("passphrase"))
    );
    assert_eq!(
        parse(&["load-key", "tank/a", "5", "bad\u{7}passphrase"]),
        Err(Invalid("passphrase"))
    );
    assert_eq!(
        parse(&["create-encrypted", "tank", SECRET]),
        Err(Invalid("dataset"))
    );
    assert_eq!(
        parse(&["load-key", "tank", "5", SECRET]),
        Err(Invalid("dataset"))
    );
    assert_eq!(parse(&["unload-key", "tank/a", "x"]), Err(Invalid("guid")));
}

#[test]
fn each_request_is_served_by_one_class_and_asks_one_action() {
    let cases: [(&[&str], Class, &str); 12] = [
        (&["list"], Class::Read, ACTION_ZFS_READ),
        (
            &["create-dataset", "tank/a"],
            Class::Dataset,
            ACTION_ZFS_MANAGE,
        ),
        (
            &["set", "tank", "1", "atime", "off"],
            Class::Dataset,
            ACTION_ZFS_MANAGE,
        ),
        (
            &["snapshot", "tank", "1", "a"],
            Class::Dataset,
            ACTION_ZFS_MANAGE,
        ),
        (&["scrub", "tank", "1"], Class::Pool, ACTION_ZFS_MANAGE),
        (&["export", "tank", "1"], Class::Pool, ACTION_ZFS_MANAGE),
        (
            &["create-pool", "t", "stripe", "/dev/sdb"],
            Class::Create,
            ACTION_ZFS_MANAGE,
        ),
        (
            &["destroy-dataset", "tank/a", "1"],
            Class::Destroy,
            ACTION_ZFS_DESTROY,
        ),
        (
            &["destroy-snapshot", "tank/a@b", "1"],
            Class::Destroy,
            ACTION_ZFS_DESTROY,
        ),
        (
            &["create-encrypted", "tank/a", SECRET],
            Class::Key,
            ACTION_ZFS_KEY,
        ),
        (
            &["load-key", "tank/a", "1", SECRET],
            Class::Key,
            ACTION_ZFS_KEY,
        ),
        (&["unload-key", "tank/a", "1"], Class::Key, ACTION_ZFS_KEY),
    ];
    for (fields, class, action) in cases {
        let request = parse(fields).unwrap();
        assert_eq!(
            (request.class(), request.action()),
            (class, action),
            "{fields:?}"
        );
    }
}

#[test]
fn the_passphrase_is_not_among_the_words_of_the_bus_and_comes_back_with_the_pipe() {
    let secret = crate::zfs::Passphrase::new(SECRET).unwrap();
    for fields in [
        ["create-encrypted", "tank/a", SECRET].as_slice(),
        ["load-key", "tank/a", "5", SECRET].as_slice(),
    ] {
        let request = parse(fields).unwrap();
        let on_the_bus = request.bus_fields();
        assert_eq!(on_the_bus.len(), fields.len() - 1);
        assert!(
            !on_the_bus.iter().any(|w| w.contains(SECRET)),
            "{on_the_bus:?}"
        );
        assert_eq!(Request::from_bus(&on_the_bus, &secret), Ok(request.clone()));
        assert_eq!(request.secret(), Some(&secret));
    }
}

#[test]
fn what_has_no_passphrase_says_none_and_is_not_made_with_one() {
    let secret = crate::zfs::Passphrase::new(SECRET).unwrap();
    for fields in [
        ["list"].as_slice(),
        ["scrub", "tank", "1"].as_slice(),
        ["create-dataset", "tank/a"].as_slice(),
        ["unload-key", "tank/a", "1"].as_slice(),
        ["destroy-snapshot", "tank/a@b", "1"].as_slice(),
    ] {
        let request = parse(fields).unwrap();
        assert_eq!(request.secret(), None);
        assert_eq!(request.bus_fields(), fields);
        assert_eq!(
            Request::from_bus(&request.bus_fields(), &secret),
            Err(Invalid("request")),
            "{fields:?}"
        );
    }
}
