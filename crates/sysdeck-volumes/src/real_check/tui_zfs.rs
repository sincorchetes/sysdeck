//! The ZFS tab with the keyboard: a pool made with `n`, datasets with `d`, an encrypted one with
//! its passphrase typed twice, its key unloaded with `u` and loaded with `l` (a wrong passphrase
//! first), a snapshot with `t`, and everything taken away with `x` and `e`.

use crossterm::event::KeyCode;

use super::{Report, candidate_index, tui::Tui};
use crate::udisks::Conn;

const POOL: &str = "tuipool";
const SECRET: &str = "tui passphrase 1";

/// Types what a confirmation asks for, and confirms.
async fn confirm(tui: &mut Tui, r: &mut Report, name: &str, asks: &str, typed: &str) {
    tui.expect(r, name, asks).await;
    tui.text(typed);
    tui.press(KeyCode::Enter);
}

pub async fn run(r: &mut Report, devices: &[String]) {
    let [device] = devices else {
        r.check("one device was given", false, devices.len());
        return;
    };
    let at = match candidate_index(&Conn::default(), device).await {
        Ok(at) => at,
        Err(error) => return r.check(&format!("{device} is offered"), false, error),
    };

    let mut tui = Tui::open();
    tui.press_n(KeyCode::Char(']'), 3);
    tui.expect_gone(r, "the ZFS tab is open and has read", "Looking for ZFS")
        .await;

    tui.press(KeyCode::Char('n'));
    tui.expect(r, "n opens the form of a new pool", "New ZFS pool")
        .await;
    tui.text(POOL);
    // Rows: the name, the layout, and then a switch for each free disk.
    tui.press_n(KeyCode::Tab, 2 + at);
    tui.press(KeyCode::Char(' '));
    tui.press(KeyCode::Enter);
    confirm(
        &mut tui,
        r,
        "it asks to type the name of the pool",
        &format!("Type {POOL}"),
        POOL,
    )
    .await;
    tui.expect(r, "the pool is listed and ONLINE", "ONLINE")
        .await;

    r.check(
        "the cursor goes to the pool",
        tui.move_to(|l| l.contains(POOL) && l.contains("ONLINE"))
            .await,
        "not found",
    );
    tui.press(KeyCode::Char('d'));
    tui.expect(
        r,
        "d opens the form of a dataset",
        &format!("New dataset in {POOL}"),
    )
    .await;
    tui.text("plain");
    tui.press(KeyCode::Enter);
    tui.expect(r, "the dataset is listed", &format!("{POOL}/plain"))
        .await;

    r.check(
        "the cursor goes to the pool again",
        tui.move_to(|l| l.contains(POOL) && l.contains("ONLINE"))
            .await,
        "not found",
    );
    tui.press(KeyCode::Char('d'));
    tui.expect(
        r,
        "d opens the form again",
        &format!("New dataset in {POOL}"),
    )
    .await;
    tui.text("vault");
    tui.press(KeyCode::Tab);
    tui.press(KeyCode::Char(' '));
    tui.press(KeyCode::Tab);
    tui.text(SECRET);
    tui.press(KeyCode::Tab);
    tui.text(SECRET);
    tui.press(KeyCode::Enter);
    tui.expect(r, "the encrypted dataset is listed as such", "encrypted")
        .await;
    r.check(
        "the passphrase is not on the screen",
        !tui.screen().contains(SECRET),
        "it is",
    );

    let vault = format!("{POOL}/vault");
    r.check(
        "the cursor goes to the encrypted dataset",
        tui.move_to(|l| l.contains(&vault)).await,
        "not found",
    );
    tui.press(KeyCode::Char('u'));
    tui.press(KeyCode::Char('y'));
    tui.expect(r, "unloading the key locks it", "locked").await;
    tui.press(KeyCode::Char('l'));
    tui.expect(r, "l asks for the passphrase", &format!("Key of {vault}"))
        .await;
    tui.text("not the passphrase");
    tui.press(KeyCode::Enter);
    tui.expect(
        r,
        "a wrong passphrase is told and nothing opens",
        "Incorrect key",
    )
    .await;
    tui.press(KeyCode::Char('l'));
    tui.text(SECRET);
    tui.press(KeyCode::Enter);
    tui.expect_gone(r, "the right passphrase opens it", "locked")
        .await;

    tui.press(KeyCode::Char('t'));
    tui.expect(
        r,
        "t opens the form of a snapshot",
        &format!("Snapshot of {vault}"),
    )
    .await;
    tui.text("s1");
    tui.press(KeyCode::Enter);
    tui.expect(r, "the snapshot is listed", "@s1").await;
    r.check(
        "the cursor goes to the snapshot",
        tui.move_to(|l| l.contains("@s1")).await,
        "not found",
    );
    tui.press(KeyCode::Char('x'));
    confirm(
        &mut tui,
        r,
        "x asks to type the name of the snapshot",
        &format!("Type {vault}@s1"),
        &format!("{vault}@s1"),
    )
    .await;
    tui.expect_gone(r, "the snapshot is gone", "@s1").await;

    for name in [vault.clone(), format!("{POOL}/plain")] {
        r.check(
            &format!("the cursor goes to {name}"),
            tui.move_to(|l| l.contains(&name)).await,
            "not found",
        );
        tui.press(KeyCode::Char('x'));
        confirm(
            &mut tui,
            r,
            &format!("x asks to type {name}"),
            &format!("Type {name}"),
            &name,
        )
        .await;
        tui.expect_gone(r, &format!("{name} is gone"), &format!("{name} "))
            .await;
    }

    r.check(
        "the cursor goes to the pool at the end",
        tui.move_to(|l| l.contains(POOL) && l.contains("ONLINE"))
            .await,
        "not found",
    );
    tui.press(KeyCode::Char('e'));
    tui.press(KeyCode::Char('y'));
    tui.expect_gone(r, "the pool is exported and gone", POOL)
        .await;
}
