#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::fs::symlink;

use common::*;
use sysdeck_backup_lvm::{Allowed, load_volumes};
use sysdeck_backup_snap::*;

const NO: [&str; 3] = ["", "", ""];

fn snap_row(tags: &str) -> String {
    row(SNAP, 7, "sri-a-s---", "data", "", NO, tags)
}

fn allowed(bench: &Bench, list: &str) -> Allowed<sysdeck_backup_lvm::LvmRunner> {
    Allowed::new(bench.runner(), VolumeList::parse(list).unwrap())
}

#[test]
fn a_volume_that_is_listed_is_read_and_snapshotted_and_one_that_is_not_is_refused_unread() {
    let bench = Bench::new();
    bench.program(
        "lvs",
        &(row("data", 1, "owi-aos---", "", "", NO, "") + &snap_row("sysdeck_backup")),
        0,
    );
    bench.program("vgs", "9\n", 0);
    bench.program("blkid", "xfs\n", 0);
    let mut class = allowed(&bench, "vg0/data\n");
    assert!(class.inspect(&pin()).is_ok());
    let plan = Plan {
        origin: pin(),
        name: SnapshotName::parse(SNAP).unwrap(),
        size: Some(512),
    };
    assert!(class.create(&plan).is_ok());
    let before = bench.log().len();
    let mut elsewhere = pin();
    elsewhere.lv = name("secrets");
    assert_eq!(class.inspect(&elsewhere), Err(RunnerError::Failed));
    let other_plan = Plan {
        origin: elsewhere.clone(),
        ..plan.clone()
    };
    assert_eq!(class.create(&other_plan), Err(RunnerError::Failed));
    elsewhere.lv = name("data");
    elsewhere.vg = name("vg1");
    assert_eq!(
        class.inspect(&elsewhere),
        Err(RunnerError::Failed),
        "the group counts"
    );
    assert_eq!(
        bench.log().len(),
        before,
        "no command was run for a volume that is not listed"
    );
}

#[test]
fn an_empty_list_allows_nothing() {
    let bench = Bench::new();
    let mut class = allowed(&bench, "# nothing yet\n");
    assert_eq!(class.inspect(&pin()), Err(RunnerError::Failed));
    assert!(bench.log().is_empty());
}

#[test]
fn what_a_snapshot_does_afterwards_does_not_ask_the_list_so_it_can_still_be_cleaned_up() {
    let bench = Bench::new();
    bench.program("lvs", &snap_row("sysdeck_backup"), 0);
    bench.lvremove_removes();
    let mut class = allowed(&bench, "vg9/other\n");
    class.remove(&snap(7)).unwrap();
    assert!(
        bench.log().iter().any(|l| l.starts_with("lvremove -f")),
        "{:?}",
        bench.log()
    );
    bench.program("lvs", &snap_row("sysdeck_backup"), 0);
    assert!(class.usage(&snap(7)).is_ok());
    assert!(class.list().is_ok());
    assert_eq!(
        class.find(&name("vg0"), &name(SNAP)).unwrap().unwrap().uuid,
        uuid(7)
    );
    assert_eq!(
        class.unmount(&bench.mount_root().join("00000000000000ab")),
        Err(RunnerError::Gone)
    );
}

#[test]
fn a_list_of_the_three_kinds_is_read_and_a_subvolume_is_not_a_volume() {
    let bench = Bench::new();
    let file = bench.volumes_file();
    let uuid = "d850e6f5-459f-44da-b3be-9a0168fd2c10";
    bench.volumes(&format!(
        "vg0/data\nzfs:tank/home\nbtrfs:{uuid}/@home /home\n"
    ));
    let list = load_volumes(&file).unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(
        list.iter().count(),
        1,
        "only the volume is the business of LVM"
    );
    bench.volumes(&format!("btrfs:{uuid}/../x\n"));
    assert_eq!(load_volumes(&file), Err(RunnerError::Failed));
}

#[test]
fn the_file_is_read_with_a_bound_and_never_through_a_link() {
    let bench = Bench::new();
    let file = bench.volumes_file();
    bench.volumes("# the volumes\nvg0/data\nvg0/home\n");
    assert_eq!(load_volumes(&file).unwrap().len(), 2);
    bench.volumes("");
    assert!(load_volumes(&file).unwrap().is_empty());
    for bad in ["vg0\n", "vg0/data\nvg0/data\n", "vg0/da ta\n"] {
        bench.volumes(bad);
        assert_eq!(load_volumes(&file), Err(RunnerError::Failed), "{bad:?}");
    }
    bench.volumes(&"# a comment\n".repeat(5461));
    assert!(
        load_volumes(&file).is_ok(),
        "under the bound, and a comment is not a volume"
    );
    bench.volumes(&"#".repeat(64 * 1024 + 1));
    assert_eq!(
        load_volumes(&file),
        Err(RunnerError::Failed),
        "one byte over the bound"
    );
    bench.volumes(&format!("{}\n", "#".repeat(64 * 1024 - 1)));
    assert!(load_volumes(&file).is_ok(), "exactly the bound");
    assert_eq!(
        load_volumes(&bench.dir.path().join("none")),
        Err(RunnerError::Failed)
    );
    let real = bench.dir.path().join("real");
    std::fs::write(&real, "vg0/data\n").unwrap();
    let link = bench.dir.path().join("link");
    symlink(&real, &link).unwrap();
    assert_eq!(
        load_volumes(&link),
        Err(RunnerError::Failed),
        "a link is not followed"
    );
    bench.volumes("vg0/d\u{e9}\n");
    assert_eq!(load_volumes(&file), Err(RunnerError::Failed));
}

#[test]
fn a_snapshot_is_activated_and_mounted_whatever_its_origin_when_it_is_ours() {
    let bench = Bench::new();
    bench.program("lvs", &snap_row("sysdeck_backup"), 0);
    bench.program("blkid", "xfs\n", 0);
    let mut class = allowed(&bench, "vg9/other\n");
    class.activate(&snap(7)).unwrap();
    assert!(
        bench.log().iter().any(|l| l.starts_with("lvchange -ay -K")),
        "{:?}",
        bench.log()
    );
    let at = bench.mount_root().join("00000000000000ab");
    class
        .mount(&snap(7), &at, mount_options(FsKind::Xfs))
        .unwrap();
    assert!(
        bench.log().iter().any(|l| l.starts_with("mount -t xfs")),
        "{:?}",
        bench.log()
    );
}

#[test]
fn a_list_with_datasets_is_read_and_the_class_of_lvm_ignores_them() {
    let dir = sysdeck_testutil::TempDir::new("lvm-list-zfs");
    let path = dir.path().join("volumes");
    std::fs::write(&path, "vg0/data /d\nzfs:tank/home /h\n").unwrap();
    let list = sysdeck_backup_lvm::load_volumes(&path).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.contains(
        &LvmName::new("vg0").unwrap(),
        &LvmName::new("data").unwrap()
    ));
    assert_eq!(list.iter().count(), 1, "only the volume is a volume of LVM");
}
