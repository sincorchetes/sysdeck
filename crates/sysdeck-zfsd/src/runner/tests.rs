use std::{cell::RefCell, collections::HashMap};

use sysdeck_core::zfs::Kind;

use super::*;

/// Answers from a table by the line of the command, and remembers every command.
#[derive(Default)]
struct Fake {
    answers: HashMap<String, String>,
    ran: RefCell<Vec<String>>,
    busy: Vec<String>,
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
                "zfs list -Hp -t filesystem -o name,used,available,mountpoint,guid",
                "tank\t5\t60\tnone\t8\ntank/home\t4\t60\t/home\t9\n",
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
    let lines = answer(&zfs, &Request::List).unwrap();
    assert_eq!(
        lines[0],
        "pool\ttank\tONLINE\t100\t40\t7\tscrub repaired 0B in 00:01:00"
    );
    assert_eq!(lines[1], "dataset\ttank\t5\t60\tnone\t8");
    assert_eq!(lines[2], "dataset\ttank/home\t4\t60\t/home\t9");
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
    assert_eq!(answer(&zfs, &Request::List).unwrap().len(), 4);
}

#[test]
fn what_is_asked_is_done_once_and_then_listed() {
    let zfs = Fake::world();
    answer(&zfs, &ask(&["snapshot", "tank/home", "9", "mon"])).unwrap();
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
        assert!(answer(&zfs, &ask(fields)).is_err(), "{fields:?}");
    }
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_pool_that_is_not_online_is_not_changed() {
    let zfs = Fake::world();
    let said = answer(&zfs, &ask(&["export", "sick", "3"])).unwrap_err();
    assert!(said.contains("DEGRADED"));
    assert!(zfs.changes().is_empty());
}

#[test]
fn a_dataset_with_things_under_it_is_not_destroyed() {
    let zfs = Fake::world();
    let said = answer(&zfs, &ask(&["destroy-dataset", "tank/with-child", "11"])).unwrap_err();
    assert!(said.contains("under it"));
    assert!(zfs.changes().is_empty());
    answer(&zfs, &ask(&["destroy-dataset", "tank/home", "9"])).unwrap();
    assert_eq!(zfs.changes(), ["zfs destroy tank/home"]);
}

#[test]
fn a_pool_is_made_only_of_disks_that_are_free() {
    let mut zfs = Fake::world();
    zfs.busy.push("/dev/sdc".into());
    let request = ask(&["create-pool", "new", "mirror", "/dev/sdb", "/dev/sdc"]);
    assert!(answer(&zfs, &request).unwrap_err().contains("in use"));
    assert!(zfs.changes().is_empty());
    zfs.busy.clear();
    answer(&zfs, &request).unwrap();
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
        answer(&Failing, &Request::List)
            .unwrap_err()
            .contains("does not exist")
    );
    let request = Request::CreatePool {
        name: "t".into(),
        kind: Kind::Stripe,
        devices: vec!["/dev/sdb".into()],
    };
    assert!(answer(&Failing, &request).is_err());
}
