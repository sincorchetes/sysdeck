use sysdeck_packagekit::{Error, Exit, Finished};

use super::why_not;

fn ended(exit: Exit, error: Option<&str>) -> Result<Finished, Error> {
    Ok(Finished {
        exit,
        error: error.map(str::to_owned),
    })
}

#[test]
fn only_a_change_that_went_well_has_nothing_to_explain() {
    assert_eq!(why_not(&ended(Exit::Success, None)), None);
    for (result, wanted) in [
        (ended(Exit::Cancelled, None), "Cancelled"),
        (ended(Exit::Failed, Some("no space left")), "no space left"),
        (
            ended(Exit::NeedsSomethingElse, Some("a key")),
            "cannot be given",
        ),
        (Err(Error::Unavailable), "not available"),
    ] {
        let text = why_not(&result).unwrap();
        assert!(text.contains(wanted), "{text}");
    }
}
