//! The Btrfs tab with the keyboard: a filesystem made with `n` and confirmed by typing its label,
//! a subvolume with `v`, a snapshot with `p`, and the snapshot removed with `x`.

use crossterm::event::KeyCode;

use super::{Report, btrfs, candidate_index, settle, tui::Tui};
use crate::{btrfs::bus::Bus, udisks::Conn};

const LABEL: &str = "tuifs";

pub async fn run(r: &mut Report, devices: &[String]) {
    let [first, second] = devices else {
        r.check("two devices were given", false, devices.len());
        return;
    };
    let conn = Conn::default();
    let mut at = Vec::new();
    for device in [first, second] {
        match candidate_index(&conn, device).await {
            Ok(index) => at.push(index),
            Err(error) => return r.check(&format!("{device} is offered"), false, error),
        }
    }
    at.sort_unstable();

    let mut tui = Tui::open();
    tui.press_n(KeyCode::Char(']'), 2);
    tui.expect_gone(r, "the Btrfs tab is open and has read", "Looking for Btrfs")
        .await;

    tui.press(KeyCode::Char('n'));
    tui.expect(
        r,
        "n opens the form of a new filesystem",
        "New Btrfs filesystem",
    )
    .await;
    tui.text(LABEL);
    // Rows: the label, the two levels, and then a switch for each free disk.
    tui.press_n(KeyCode::Tab, 3 + at[0]);
    tui.press(KeyCode::Char(' '));
    tui.press_n(KeyCode::Tab, at[1] - at[0]);
    tui.press(KeyCode::Char(' '));
    tui.press(KeyCode::Enter);
    tui.expect(
        r,
        "it asks to type the label, and which disks are erased",
        &format!("Type {LABEL}"),
    )
    .await;
    tui.text(LABEL);
    tui.press(KeyCode::Enter);
    tui.expect(
        r,
        "the new filesystem is listed with its two devices",
        &format!("{LABEL} (2 devices)"),
    )
    .await;

    // UDisks2 reads subvolumes through the mount: mounting is the Disks panel's.
    let bus = Bus::default();
    let fs = btrfs::fs_of(&bus, LABEL).await;
    if let Some(fs) = r.step("find the new filesystem", fs) {
        r.step(
            "mount it, as the Disks panel does",
            btrfs::mount(&conn, &fs.block).await,
        );
    }
    settle().await;
    tui.expect(r, "the list says where it is mounted", "mounted at")
        .await;

    r.check(
        "the cursor goes to the filesystem",
        tui.move_to(|l| l.contains(LABEL)).await,
        "not found",
    );
    tui.press(KeyCode::Char('v'));
    tui.expect(r, "v opens the form of a subvolume", "New subvolume")
        .await;
    tui.text("data");
    tui.press(KeyCode::Enter);
    tui.expect(r, "the subvolume is listed", "  data").await;

    r.check(
        "the cursor goes to the subvolume",
        tui.move_to(|l| l.trim_start_matches(['\u{25b8}', ' ']).starts_with("data"))
            .await,
        "not found",
    );
    tui.press(KeyCode::Char('p'));
    tui.expect(r, "p opens the form of a snapshot", "Snapshot of data")
        .await;
    tui.text("snap");
    tui.press(KeyCode::Enter);
    tui.expect(r, "the snapshot is listed", "  snap").await;

    r.check(
        "the cursor goes to the snapshot",
        tui.move_to(|l| l.trim_start_matches(['\u{25b8}', ' ']).starts_with("snap"))
            .await,
        "not found",
    );
    tui.press(KeyCode::Char('x'));
    tui.expect(r, "x asks to type the place of the snapshot", "Type snap")
        .await;
    tui.text("snap");
    tui.press(KeyCode::Enter);
    tui.expect_gone(r, "the snapshot is gone", "  snap").await;

    r.check(
        "the cursor goes to the filesystem again",
        tui.move_to(|l| l.contains(LABEL)).await,
        "not found",
    );
    tui.press(KeyCode::Char('l'));
    tui.expect(
        r,
        "a label is not changed while it is mounted, and it says so",
        "unmount it",
    )
    .await;
}
