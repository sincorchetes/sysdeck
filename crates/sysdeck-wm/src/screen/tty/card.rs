//! Which graphics cards drive the monitors: the one of the boot, or the one the user names; or
//! all of them, if the user asks.

use std::env;
use std::error::Error;
use std::path::PathBuf;

use sysdeck_compositor::backend::udev::{all_gpus, primary_gpu};

const CHOICE: &str = "SYSDECK_WM_CARD";
/// `all` drives the monitors of every card there is, the first one the primary.
const EVERY: &str = "SYSDECK_WM_CARDS";

/// The cards to open, the first being the one that does the rest of the work (the buffers of
/// the programs, the screenshots): what `SYSDECK_WM_CARD` names (a path such as
/// `/dev/dri/card0`), or else the primary one of the seat; and with `SYSDECK_WM_CARDS=all`, the
/// others after it. Only that one if a card is named.
pub fn chosen(seat: &str) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let cards = all_gpus(seat)?;
    let wanted = env::var_os(CHOICE).map(PathBuf::from);
    let every = env::var_os(EVERY).is_some_and(|value| value == "all");
    let first = pick(wanted.clone(), primary_gpu(seat)?, cards.clone())?;
    Ok(ordered(first, cards, every && wanted.is_none()))
}

/// What goes before the names of the connectors of the card in this place, so that two cards
/// that both have a `DP-1` are told apart: nothing for the first.
pub fn prefix_of(index: usize) -> String {
    match index {
        0 => String::new(),
        other => format!("card{other}-"),
    }
}

/// The first card, and the others after it if they are wanted.
fn ordered(first: PathBuf, cards: Vec<PathBuf>, every: bool) -> Vec<PathBuf> {
    let mut found = vec![first];
    if every {
        let others = cards.into_iter().filter(|card| !found.contains(card));
        let others: Vec<PathBuf> = others.collect();
        found.extend(others);
    }
    found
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

    #[test]
    fn only_the_cards_after_the_first_have_a_name_of_their_own() {
        assert_eq!(prefix_of(0), "");
        assert_eq!(prefix_of(1), "card1-");
        assert_eq!(prefix_of(12), "card12-");
    }

    #[test]
    fn the_others_come_after_the_first_only_if_they_are_wanted() {
        let first = PathBuf::from("/dev/dri/card1");
        let all = ordered(first.clone(), cards(), true);
        assert_eq!(
            all,
            [
                PathBuf::from("/dev/dri/card1"),
                PathBuf::from("/dev/dri/card0")
            ]
        );
        assert_eq!(ordered(first.clone(), cards(), false), [first]);
        // A card is never twice.
        let twice = ordered("/dev/dri/card0".into(), cards(), true);
        assert_eq!(twice.len(), 2);
    }
}
