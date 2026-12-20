//! A subvolume is a row like a volume or a dataset, and its name is whole.

use super::*;

const FS: &str = "d850e6f5-459f-44da-b3be-9a0168fd2c10";

fn lines(texts: &[String]) -> Vec<String> {
    texts.to_vec()
}

#[test]
fn a_subvolume_is_a_row_with_its_prefix_its_whole_name_and_its_calendar() {
    let name = format!("btrfs:{FS}/@/var/lib");
    let report = parse(&lines(&[
        "volume vg0/data".to_owned(),
        format!("volume {name}"),
        format!("calendar {name} state=offline late=7200 ok=1 failed=- last=2 next=now"),
    ]));
    assert_eq!(report.rows.len(), 2);
    assert_eq!(report.rows[1].name, name);
    let calendar = report.rows[1].calendar.unwrap();
    assert_eq!(
        (calendar.standing, calendar.late),
        (Standing::Offline, Some(7200))
    );
    assert_eq!(report.ignored, 0);
}

#[test]
fn a_long_subvolume_name_is_a_row_and_what_is_not_a_subvolume_is_not() {
    let longest = format!("btrfs:{FS}/{}", ["aaaaaaaaaaa"; 16].join("/"));
    assert!(longest.len() < 260, "it fits what the question shows whole");
    assert_eq!(parse(&lines(&[format!("volume {longest}")])).rows.len(), 1);
    for bad in [
        "volume btrfs:",
        "volume btrfs:nope/@home",
        "volume btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10",
        "volume btrfs:d850e6f5-459f-44da-b3be-9a0168fd2c10/../x",
        "volume BTRFS:d850e6f5-459f-44da-b3be-9a0168fd2c10/@home",
    ] {
        let report = parse(&lines(&[bad.to_owned()]));
        assert_eq!((report.rows.len(), report.ignored), (0, 1), "{bad:?}");
    }
}
