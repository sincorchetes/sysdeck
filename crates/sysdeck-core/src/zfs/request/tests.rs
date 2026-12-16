use super::*;
use crate::{
    wire::{ACTION_ZFS_DESTROY, ACTION_ZFS_MANAGE, ACTION_ZFS_READ},
    zfs::{MAX_DEVICES, kind::Kind},
};

fn parse(fields: &[&str]) -> Result<Request, Invalid> {
    Request::from_fields(fields)
}

fn args(request: &Request) -> (Program, String) {
    let command = request.command().expect("a command");
    (command.program, command.args.join(" "))
}

#[test]
fn each_request_becomes_one_command_with_nothing_more() {
    let cases: [(&[&str], Program, &str); 8] = [
        (&["scrub", "tank", "1"], Program::Zpool, "scrub tank"),
        (
            &["scrub-stop", "tank", "1"],
            Program::Zpool,
            "scrub -s tank",
        ),
        (
            &["create-pool", "tank", "stripe", "/dev/sdb"],
            Program::Zpool,
            "create -m none -o cachefile=none tank /dev/sdb",
        ),
        (
            &["create-pool", "tank", "raidz1", "/dev/sdb", "/dev/sdc"],
            Program::Zpool,
            "create -m none -o cachefile=none tank raidz1 /dev/sdb /dev/sdc",
        ),
        (&["export", "tank", "1"], Program::Zpool, "export tank"),
        (
            &["create-dataset", "tank/a"],
            Program::Zfs,
            "create -u tank/a",
        ),
        (
            &["set", "tank/a", "1", "compression", "lz4"],
            Program::Zfs,
            "set compression=lz4 tank/a",
        ),
        (
            &["snapshot", "tank/a", "1", "mon"],
            Program::Zfs,
            "snapshot tank/a@mon",
        ),
    ];
    for (fields, program, line) in cases {
        assert_eq!(
            args(&parse(fields).unwrap()),
            (program, line.to_owned()),
            "{fields:?}"
        );
    }
    assert_eq!(
        args(&parse(&["destroy-dataset", "tank/a", "1"]).unwrap()),
        (Program::Zfs, "destroy tank/a".into())
    );
    assert_eq!(
        args(&parse(&["destroy-snapshot", "tank/a@b", "1"]).unwrap()),
        (Program::Zfs, "destroy tank/a@b".into())
    );
    assert_eq!(Request::List.command(), None);
}

#[test]
fn no_command_has_a_flag_that_forces_or_goes_down_the_tree() {
    for request in [
        parse(&["destroy-dataset", "tank/a", "1"]),
        parse(&["destroy-snapshot", "tank/a@b", "1"]),
        parse(&["create-pool", "tank", "mirror", "/dev/sdb", "/dev/sdc"]),
        parse(&["export", "tank", "1"]),
    ] {
        let command = request.unwrap().command().unwrap();
        assert!(
            !command
                .args
                .iter()
                .any(|a| ["-f", "-r", "-R", "-F"].contains(&a.as_str()))
        );
    }
}

#[test]
fn a_request_is_read_back_from_its_words() {
    for fields in [
        vec!["list"],
        vec!["scrub", "tank", "7"],
        vec![
            "create-pool",
            "tank",
            "raidz2",
            "/dev/sdb",
            "/dev/sdc",
            "/dev/sdd",
        ],
        vec!["set", "tank", "7", "mountpoint", "none"],
        vec!["destroy-snapshot", "tank/a@b", "7"],
    ] {
        assert_eq!(parse(&fields).unwrap().fields(), fields);
    }
}

#[test]
fn what_is_not_allowed_is_refused_and_says_which_part() {
    let cases: [(&[&str], &str); 17] = [
        (&[], "request"),
        (&["destroy-pool", "tank", "1"], "request"),
        (&["scrub", "-s", "1"], "pool"),
        (&["scrub", "tank", "x"], "guid"),
        (&["create-pool", "mirror", "stripe", "/dev/sdb"], "pool"),
        (&["create-pool", "tank", "draid", "/dev/sdb"], "kind"),
        (&["create-pool", "tank", "mirror", "/dev/sdb"], "devices"),
        (&["create-pool", "tank", "stripe"], "devices"),
        (&["create-pool", "tank", "stripe", "/etc/passwd"], "device"),
        (
            &["create-pool", "tank", "mirror", "/dev/sdb", "/dev/sdb"],
            "device",
        ),
        (&["create-dataset", "tank"], "dataset"),
        (&["create-dataset", "tank/-r"], "dataset"),
        (&["set", "tank", "1", "sharenfs", "on"], "property"),
        (&["set", "tank", "1", "mountpoint", "/usr"], "value"),
        (&["snapshot", "tank", "1", "a/b"], "label"),
        (&["destroy-dataset", "tank", "1"], "dataset"),
        (&["destroy-snapshot", "tank/a", "1"], "snapshot"),
    ];
    for (fields, part) in cases {
        assert_eq!(parse(fields), Err(Invalid(part)), "{fields:?}");
    }
}

#[test]
fn a_pool_has_at_most_so_many_devices() {
    let devices: Vec<String> = (0..=MAX_DEVICES).map(|n| format!("/dev/sd{n}")).collect();
    let mut fields = vec!["create-pool", "tank", "stripe"];
    fields.extend(devices.iter().map(String::as_str));
    assert_eq!(parse(&fields), Err(Invalid("request")));
    assert!(parse(&fields[..3 + MAX_DEVICES]).is_ok());
}

#[test]
fn what_is_destroyed_has_its_own_action_and_what_only_reads_the_lightest() {
    assert_eq!(Request::List.action(), ACTION_ZFS_READ);
    assert_eq!(
        parse(&["scrub", "tank", "1"]).unwrap().action(),
        ACTION_ZFS_MANAGE
    );
    assert_eq!(
        parse(&["create-dataset", "tank/a"]).unwrap().action(),
        ACTION_ZFS_MANAGE
    );
    assert_eq!(
        parse(&["destroy-dataset", "tank/a", "1"]).unwrap().action(),
        ACTION_ZFS_DESTROY
    );
    assert_eq!(
        parse(&["destroy-snapshot", "tank/a@b", "1"])
            .unwrap()
            .action(),
        ACTION_ZFS_DESTROY
    );
}

#[test]
fn what_is_changed_is_pinned_by_its_guid() {
    assert_eq!(
        parse(&["export", "tank", "5"]).unwrap().pinned(),
        Some((true, "tank", "5"))
    );
    assert_eq!(
        parse(&["set", "tank/a", "6", "atime", "off"])
            .unwrap()
            .pinned(),
        Some((false, "tank/a", "6"))
    );
    assert_eq!(
        parse(&["destroy-snapshot", "tank/a@b", "7"])
            .unwrap()
            .pinned(),
        Some((false, "tank/a@b", "7"))
    );
    assert_eq!(Request::List.pinned(), None);
    assert_eq!(parse(&["create-dataset", "tank/a"]).unwrap().pinned(), None);
}

#[test]
fn the_journal_says_what_was_asked() {
    assert_eq!(
        parse(&["destroy-dataset", "tank/a", "1"])
            .unwrap()
            .describe(),
        "zfs destroy-dataset tank/a 1"
    );
    assert_eq!(Kind::parse("raidz3").map(Kind::fewest), Some(4));
    assert_eq!(Kind::parse("stripe").map(Kind::fewest), Some(1));
    assert_eq!(Kind::parse("raid5"), None);
}

mod secrets;
