//! Which graphics card drives the monitors: the one of the boot, or the one the user names.

use std::env;
use std::error::Error;
use std::path::PathBuf;

use smithay::backend::udev::{all_gpus, primary_gpu};

const CHOICE: &str = "SYSDECK_WM_CARD";

/// The card to open: what `SYSDECK_WM_CARD` names (a path such as `/dev/dri/card0`), or else
/// the primary one of the seat.
pub fn chosen(seat: &str) -> Result<PathBuf, Box<dyn Error>> {
    let cards = all_gpus(seat)?;
    let wanted = env::var_os(CHOICE).map(PathBuf::from);
    pick(wanted, primary_gpu(seat)?, cards)
}

fn pick(
    wanted: Option<PathBuf>,
    primary: Option<PathBuf>,
    cards: Vec<PathBuf>,
) -> Result<PathBuf, Box<dyn Error>> {
    if let Some(wanted) = wanted {
        return if cards.contains(&wanted) {
            Ok(wanted)
        } else {
            Err(format!(
                "{CHOICE} names {}, which is none of {cards:?}",
                wanted.display()
            )
            .into())
        };
    }
    primary
        .or_else(|| cards.into_iter().next())
        .ok_or_else(|| "there is no graphics card".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards() -> Vec<PathBuf> {
        vec!["/dev/dri/card0".into(), "/dev/dri/card1".into()]
    }

    #[test]
    fn the_card_named_wins_over_the_primary() {
        let picked = pick(
            Some("/dev/dri/card0".into()),
            Some("/dev/dri/card1".into()),
            cards(),
        );
        assert_eq!(picked.ok(), Some(PathBuf::from("/dev/dri/card0")));
    }

    #[test]
    fn a_card_that_is_not_there_is_an_error_and_not_another_card() {
        let picked = pick(
            Some("/dev/dri/card7".into()),
            Some("/dev/dri/card1".into()),
            cards(),
        );
        assert!(picked.is_err());
    }

    #[test]
    fn with_no_choice_the_primary_goes_first_and_then_any() {
        let primary = pick(None, Some("/dev/dri/card1".into()), cards());
        assert_eq!(primary.ok(), Some(PathBuf::from("/dev/dri/card1")));
        let any = pick(None, None, cards());
        assert_eq!(any.ok(), Some(PathBuf::from("/dev/dri/card0")));
        assert!(pick(None, None, Vec::new()).is_err());
    }
}
