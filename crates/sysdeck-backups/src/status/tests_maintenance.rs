//! How the maintenance of the repository is shown on the status tab: its state in words, when the last round
//! ended and what its check and its restore test said, and nothing when the service did not say it.

use super::tests::*;

const AT: u64 = super::tests::READ - 3 * 86_400;

fn volume() -> Vec<String> {
    vec![
        "volume vg0/data".to_owned(),
        calendar("vg0/data", "current", "no", "1700000000", "-", "3600"),
    ]
}

async fn shown(maintenance: &str) -> String {
    let mut lines = volume();
    lines.push(maintenance.to_owned());
    let fake = fake(&lines);
    let mut panel = opened(&fake).await;
    screen(&mut panel)
}

#[tokio::test]
async fn a_round_that_went_well_says_when_it_ended_and_what_its_steps_said() {
    let said = shown(&format!("maintenance state=ok at={AT} check=ok restore=ok")).await;
    assert!(
        said.contains("Maintenance of the repository: all went well"),
        "{said}"
    );
    assert!(said.contains("Last round 3 d ago"), "{said}");
    assert!(said.contains("check: ok"), "{said}");
    assert!(said.contains("restore test: ok"), "{said}");
    // The volumes are still there, below.
    assert!(said.contains("vg0/data"), "{said}");
}

#[tokio::test]
async fn a_round_that_found_a_problem_says_which_step() {
    let said = shown(&format!(
        "maintenance state=failed at={AT} check=ok restore=failed"
    ))
    .await;
    assert!(said.contains("the last round found a problem"), "{said}");
    assert!(
        said.contains("check: ok") && said.contains("restore test: failed"),
        "{said}"
    );
    let both = shown(&format!(
        "maintenance state=failed at={AT} check=failed restore=-"
    ))
    .await;
    assert!(
        both.contains("check: failed") && both.contains("restore test: not run"),
        "{both}"
    );
}

#[tokio::test]
async fn each_other_state_is_said_in_its_own_words() {
    for (line, words) in [
        (
            "maintenance state=none at=- check=- restore=-",
            "no round yet",
        ),
        (
            "maintenance state=interrupted at=1699900000 check=- restore=-",
            "the last round was cut short",
        ),
        (
            "maintenance state=unreadable at=- check=- restore=-",
            "what the last round left cannot be read",
        ),
        (
            "maintenance state=brand-new at=- check=- restore=-",
            "a state that this panel does not know",
        ),
    ] {
        let said = shown(line).await;
        assert!(said.contains(words), "{line}: {said}");
    }
}

#[tokio::test]
async fn a_maintenance_that_stopped_says_so_with_or_without_a_last_round() {
    let with = shown(&format!(
        "maintenance state=stale at={} check=ok restore=ok",
        AT - 20 * 86_400
    ))
    .await;
    assert!(with.contains("no round has run for two weeks"), "{with}");
    assert!(with.contains("Last round 23 d ago"), "{with}");
    let without = shown("maintenance state=stale at=- check=- restore=-").await;
    assert!(
        without.contains("no round has run for two weeks"),
        "{without}"
    );
    assert!(
        without.contains("No round has left a word yet."),
        "{without}"
    );
}

#[tokio::test]
async fn a_service_that_says_nothing_of_it_leaves_no_trace_of_it_on_the_screen() {
    let fake = fake(&volume());
    let mut panel = opened(&fake).await;
    let said = screen(&mut panel);
    assert!(!said.contains("Maintenance"), "{said}");
    assert!(said.contains("vg0/data"), "{said}");
}

#[tokio::test]
async fn nothing_that_is_not_in_the_catalog_of_words_reaches_the_screen() {
    // A control character in a field is not a field: the line is refused and the screen does not hold it.
    let said = shown("maintenance state=ok at=- check=ok\u{1b}[31m restore=ok").await;
    assert!(!said.contains('\u{1b}'), "{said:?}");
    assert!(!said.contains("Maintenance of the repository"), "{said}");
}

#[test]
fn the_words_are_in_both_catalogs_and_in_spanish_they_are_not_the_english_ones() {
    for key in [
        "maintenance_title",
        "maintenance_state_none",
        "maintenance_state_ok",
        "maintenance_state_interrupted",
        "maintenance_state_failed",
        "maintenance_state_stale",
        "maintenance_state_unreadable",
        "maintenance_state_unknown",
        "maintenance_never",
        "maintenance_verdict_ok",
        "maintenance_verdict_failed",
        "maintenance_verdict_not_run",
    ] {
        let english = rust_i18n::t!(key, locale = "en-US");
        let spanish = rust_i18n::t!(key, locale = "es-ES");
        assert!(!english.is_empty() && !spanish.is_empty(), "{key}");
        assert_ne!(english, spanish, "{key}");
    }
    let detail = rust_i18n::t!(
        "maintenance_detail",
        locale = "es-ES",
        when = "hace 3 d",
        check = "correcta",
        restore = "con fallo"
    );
    assert_eq!(
        detail,
        "Última ronda hace 3 d · comprobación: correcta · prueba de restauración: con fallo"
    );
}
