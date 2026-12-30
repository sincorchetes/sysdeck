use std::{cell::RefCell, collections::HashMap};

use sysdeck_core::zfs::Kind;

use super::*;

/// What the sub-service of the class of the request does with it.
fn serve(zfs: &impl Zfs, request: &Request) -> Reply {
    answer(zfs, request, request.class())
}

/// Answers from a table by the line of the command, and remembers every command.
#[derive(Default)]
struct Fake {
    answers: HashMap<String, String>,
    ran: RefCell<Vec<String>>,
    busy: Vec<String>,
    /// The passphrase each command was given, if it was given one.
    secrets: RefCell<Vec<Option<String>>>,
}

impl Fake {
    fn world() -> Self {
        let answers = [
            (
                "zpool list -Hp -o name,health,size,allocated,guid",
                "tank\tONLINE\t100\t40\t7\n",
            ),
            (
                "zpool status -p",
                "  pool: tank\n state: ONLINE\n  scan: scrub repaired 0B in 00:01:00\n",
            ),
            (
                "zfs list -Hp -t filesystem -o name,used,available,mountpoint,guid,encryption,keystatus,mounted",
                "tank\t5\t60\tnone\t8\toff\t-\tno\ntank/home\t4\t60\t/home\t9\taes-256-gcm\tunavailable\tyes\n",
            ),
            (
                "zfs list -Hp -t snapshot -o name,used,guid",
                "tank/home@a\t1\t10\n",
            ),
            ("zpool list -Hp -o guid,health tank", "7\tONLINE\n"),
            ("zpool list -Hp -o guid,health sick", "3\tDEGRADED\n"),
            ("zfs list -Hp -t all -o guid tank/home", "9\n"),
            ("zfs list -Hp -t all -o guid tank/home@a", "10\n"),
            ("zfs list -Hp -t all -o name -r tank/home", "tank/home\n"),
            (
                "zfs list -Hp -t all -o name -r tank/with-child",
                "tank/with-child\ntank/with-child/x\n",
            ),
            ("zfs list -Hp -t all -o guid tank/with-child", "11\n"),
        ];
        Self {
            answers: answers
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..Self::default()
        }
    }

    /// The commands that changed something.
    fn changes(&self) -> Vec<String> {
        let reads = ["list", "status"];
        self.ran
            .borrow()
            .iter()
            .filter(|line| !reads.iter().any(|r| line.split(' ').nth(1) == Some(r)))
            .cloned()
            .collect()
    }
}

impl Zfs for Fake {
    fn run(&self, command: &Command) -> Result<String, String> {
        let program = if command.program == Program::Zpool {
            "zpool"
        } else {
            "zfs"
        };
        let line = format!("{program} {}", command.args.join(" "));
        self.ran.borrow_mut().push(line.clone());
        let secret = command.stdin.as_ref().map(|p| p.expose().to_owned());
        self.secrets.borrow_mut().push(secret);
        Ok(self.answers.get(&line).cloned().unwrap_or_default())
    }

    fn device_free(&self, device: &str) -> Result<(), String> {
        if self.busy.iter().any(|b| b == device) {
            Err(format!("{device} is in use"))
        } else {
            Ok(())
        }
    }
}

fn ask(fields: &[&str]) -> Request {
    Request::from_fields(fields).unwrap()
}

#[test]
fn the_listing_is_what_is_there_with_the_last_scrub_of_each_pool() {
    let zfs = Fake::world();
    let lines = serve(&zfs, &Request::List).unwrap();
    assert_eq!(
        lines[0],
        "pool\ttank\tONLINE\t100\t40\t7\tscrub repaired 0B in 00:01:00"
    );
    assert_eq!(lines[1], "dataset\ttank\t5\t60\tnone\t8\toff\t-\tno");
    assert_eq!(
        lines[2],
        "dataset\ttank/home\t4\t60\t/home\t9\taes-256-gcm\tunavailable\tyes"
    );
    assert_eq!(lines[3], "snapshot\ttank/home@a\t1\t10");
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_listing_with_what_zfs_made_up_keeps_only_what_is_valid() {
    let mut zfs = Fake::world();
    zfs.answers.insert(
        "zfs list -Hp -t snapshot -o name,used,guid".into(),
        "tank/home@a\t1\t10\n-r\t1\t2\nnonsense\n".into(),
    );
    let lines = serve(&zfs, &Request::List).unwrap();
    // The four that are valid, and the line that says that two were left out.
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert_eq!(lines[4], "left\t2");
}

#[test]
fn what_is_asked_is_done_once_and_then_listed() {
    let zfs = Fake::world();
    serve(&zfs, &ask(&["snapshot", "tank/home", "9", "mon"])).unwrap();
    assert_eq!(zfs.changes(), ["zfs snapshot tank/home@mon"]);
    assert_eq!(
        zfs.ran.borrow().last().unwrap(),
        "zfs list -Hp -t snapshot -o name,used,guid"
    );
}

#[test]
fn a_target_that_is_not_the_one_chosen_is_not_changed() {
    let zfs = Fake::world();
    for fields in [
        &["export", "tank", "8"][..],
        &["destroy-snapshot", "tank/home@a", "9"],
        &["set", "tank/home", "1", "atime", "off"],
        &["scrub", "gone", "7"],
        &["destroy-dataset", "tank/gone", "1"],
    ] {
        assert!(serve(&zfs, &ask(fields)).is_err(), "{fields:?}");
    }
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_pool_that_is_not_online_is_not_changed() {
    let zfs = Fake::world();
    let said = serve(&zfs, &ask(&["export", "sick", "3"])).unwrap_err();
    assert!(said.contains("DEGRADED"));
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_dataset_with_things_under_it_is_not_destroyed() {
    let zfs = Fake::world();
    let said = serve(&zfs, &ask(&["destroy-dataset", "tank/with-child", "11"])).unwrap_err();
    assert!(said.contains("under it"));
    assert!(zfs.changes().is_empty());
    serve(&zfs, &ask(&["destroy-dataset", "tank/home", "9"])).unwrap();
    assert_eq!(zfs.changes(), ["zfs destroy tank/home"]);
}

#[test]
fn a_pool_is_made_only_of_disks_that_are_free() {
    let mut zfs = Fake::world();
    zfs.busy.push("/dev/sdc".into());
    let request = ask(&["create-pool", "new", "mirror", "/dev/sdb", "/dev/sdc"]);
    assert!(serve(&zfs, &request).unwrap_err().contains("in use"));
    assert!(zfs.changes().is_empty());
    zfs.busy.clear();
    serve(&zfs, &request).unwrap();
    assert_eq!(
        zfs.changes(),
        ["zpool create -m none -o cachefile=none new mirror /dev/sdb /dev/sdc"]
    );
}

#[test]
fn a_failure_of_zfs_is_said_and_nothing_is_listed() {
    struct Failing;
    impl Zfs for Failing {
        fn run(&self, _: &Command) -> Result<String, String> {
            Err("cannot open 'x': dataset does not exist".to_owned())
        }
        fn device_free(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }
    assert!(
        serve(&Failing, &Request::List)
            .unwrap_err()
            .contains("does not exist")
    );
    let request = Request::CreatePool {
        name: "t".into(),
        kind: Kind::Stripe,
        devices: vec!["/dev/sdb".into()],
    };
    assert!(serve(&Failing, &request).is_err());
}

#[test]
fn a_sub_service_serves_only_its_own_class() {
    let zfs = Fake::world();
    for request in [
        ask(&["destroy-dataset", "tank/home", "9"]),
        ask(&["create-encrypted", "tank/new", "correct horse"]),
        ask(&["create-pool", "new", "stripe", "/dev/sdb"]),
    ] {
        for class in Class::ALL.into_iter().filter(|c| *c != request.class()) {
            let said = answer(&zfs, &request, class).unwrap_err();
            assert!(said.contains(class.word()), "{said}");
        }
    }
    assert!(
        zfs.ran.borrow().is_empty(),
        "nothing was run for a request of another class"
    );
}

#[test]
fn the_key_class_gives_the_passphrase_on_the_standard_input_and_to_nothing_else() {
    let zfs = Fake::world();
    serve(
        &zfs,
        &ask(&["create-encrypted", "tank/new", "correct horse"]),
    )
    .unwrap();
    serve(
        &zfs,
        &ask(&["load-key", "tank/home", "9", "another secret"]),
    )
    .unwrap();
    serve(&zfs, &ask(&["unload-key", "tank/home", "9"])).unwrap();
    let changes = zfs.changes();
    assert_eq!(changes.len(), 3);
    assert!(changes[0].starts_with("zfs create -u -o encryption=aes-256-gcm"));
    assert_eq!(changes[1], "zfs load-key tank/home");
    assert_eq!(changes[2], "zfs unload-key tank/home");
    assert!(
        !changes
            .iter()
            .any(|c| c.contains("secret") || c.contains("horse"))
    );
    let given: Vec<_> = zfs.secrets.borrow().iter().flatten().cloned().collect();
    assert_eq!(given, ["correct horse", "another secret"]);
}

#[test]
fn a_key_is_loaded_only_into_the_dataset_that_was_chosen() {
    let zfs = Fake::world();
    let said = serve(
        &zfs,
        &ask(&["load-key", "tank/home", "1", "another secret"]),
    )
    .unwrap_err();
    assert!(said.contains("not what was chosen"));
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_mountpoint_through_a_link_is_not_set_and_one_that_is_not_there_yet_is() {
    let set = |value: &str| Request::SetProperty {
        dataset: "tank/data".into(),
        guid: "7".into(),
        property: sysdeck_core::zfs::prop::Property::Mountpoint,
        value: value.into(),
    };
    // `/proc/self` is a link on every Linux.
    assert!(check_mountpoint(&set("/proc/self/data")).is_err());
    assert_eq!(check_mountpoint(&set("/sysdeck-not-there-x/data")), Ok(()));
    assert_eq!(check_mountpoint(&set("none")), Ok(()));
}
