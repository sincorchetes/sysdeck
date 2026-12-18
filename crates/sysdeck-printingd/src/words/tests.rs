use sysdeck_testutil::assert_same_keys;

use super::*;

#[test]
fn every_word_is_in_every_language() {
    assert_same_keys(
        include_str!("../../locales/en-US.yml"),
        include_str!("../../locales/es-ES.yml"),
    );
}

fn finished() -> Notice {
    Notice::Finished {
        printer: "Office".into(),
        title: "Tax return.pdf".into(),
    }
}

#[test]
fn the_title_is_in_the_text_only_when_the_user_asked_for_it() {
    rust_i18n::set_locale("en-US");
    assert_eq!(
        text(&finished(), false),
        ("Print job finished".into(), "Office".into())
    );
    assert_eq!(
        text(&finished(), true),
        (
            "Print job finished".into(),
            "Office · Tax return.pdf".into()
        )
    );
    let untitled = Notice::Finished {
        printer: "Office".into(),
        title: String::new(),
    };
    assert_eq!(text(&untitled, true).1, "Office");
}

#[test]
fn a_known_reason_is_translated_and_another_is_shown_as_it_came() {
    rust_i18n::set_locale("en-US");
    let attention = |why: &str| Notice::NeedsAttention {
        printer: "Office".into(),
        reason: why.into(),
    };
    assert_eq!(
        text(&attention("media-empty"), false).1,
        "Office · out of paper"
    );
    assert_eq!(
        text(&attention("printer-stopped"), false).1,
        "Office · the printer is stopped"
    );
    assert_eq!(
        text(&attention("weird-new-reason"), false).1,
        "Office · weird-new-reason"
    );
    assert_eq!(
        text(&attention("media-empty"), false).0,
        "Printer needs attention"
    );
}

#[test]
fn a_failure_says_its_reason_and_a_failure_with_none_says_only_where() {
    rust_i18n::set_locale("en-US");
    let failed = |why: &str| Notice::Failed {
        printer: "Office".into(),
        title: "doc".into(),
        reason: why.into(),
    };
    assert_eq!(
        text(&failed("job-aborted-by-system"), true),
        (
            "Print job failed".into(),
            "Office · doc · aborted by the system".into()
        )
    );
    assert_eq!(text(&failed(""), false).1, "Office");
}
