use std::cell::RefCell;

use futures_lite::future::block_on;

use super::*;
use crate::Status;

/// A bus with players in it that records what is sent.
struct Fake {
    players: RefCell<Vec<Player>>,
    sent: RefCell<Vec<(String, Command)>>,
}

impl Fake {
    fn with(players: Vec<Player>) -> Self {
        Self {
            players: RefCell::new(players),
            sent: RefCell::new(Vec::new()),
        }
    }
}

impl Bus for Fake {
    async fn owners(&self) -> Result<Vec<String>, Error> {
        Ok(self
            .players
            .borrow()
            .iter()
            .map(|p| p.name.clone())
            .collect())
    }

    async fn read(&self, owner: &str) -> Result<Player, Error> {
        let players = self.players.borrow();
        players
            .iter()
            .find(|p| p.name == owner)
            .cloned()
            .ok_or(Error::Gone)
    }

    async fn send(&self, owner: &str, command: Command) -> Result<(), Error> {
        self.sent.borrow_mut().push((owner.to_owned(), command));
        Ok(())
    }
}

fn player(name: &str) -> Player {
    crate::player::tests::player(name, Status::Playing)
}

fn act(fake: &Fake, name: &str, command: Command) -> Result<(), Error> {
    block_on(act_on(fake, name, command))
}

#[test]
fn a_command_goes_to_the_one_player_named_and_to_no_other() {
    let fake = Fake::with(vec![player(":1.1"), player(":1.2")]);
    act(&fake, ":1.2", Command::PlayPause).unwrap();
    act(&fake, ":1.1", Command::Stop).unwrap();
    act(&fake, ":1.2", Command::Raise).unwrap();
    let sent = fake.sent.borrow();
    assert_eq!(
        *sent,
        vec![
            (":1.2".to_owned(), Command::PlayPause),
            (":1.1".to_owned(), Command::Stop),
            (":1.2".to_owned(), Command::Raise),
        ]
    );
}

#[test]
fn a_seek_is_clamped_to_a_minute_either_way() {
    let fake = Fake::with(vec![player(":1.1")]);
    for (asked, sent) in [
        (10_000_000, 10_000_000),
        (-10_000_000, -10_000_000),
        (i64::MAX, MOST_SEEK),
        (i64::MIN, -MOST_SEEK),
        (61_000_000, MOST_SEEK),
    ] {
        act(&fake, ":1.1", Command::Seek(asked)).unwrap();
        assert_eq!(fake.sent.borrow().last().unwrap().1, Command::Seek(sent));
    }
}

#[test]
fn what_the_player_cannot_do_is_refused_and_nothing_is_sent() {
    let mut weak = player(":1.1");
    weak.can_control = false;
    weak.can_seek = false;
    weak.can_raise = false;
    let fake = Fake::with(vec![weak]);
    assert_eq!(
        act(&fake, ":1.1", Command::PlayPause),
        Err(Error::CannotControl)
    );
    assert_eq!(act(&fake, ":1.1", Command::Stop), Err(Error::CannotControl));
    assert_eq!(act(&fake, ":1.1", Command::Seek(1)), Err(Error::CannotSeek));
    assert_eq!(act(&fake, ":1.1", Command::Raise), Err(Error::CannotRaise));
    assert!(fake.sent.borrow().is_empty());
}

#[test]
fn the_capability_is_read_again_right_before_acting() {
    let fake = Fake::with(vec![player(":1.1")]);
    // Seen able, then it is not: the old reading must not be used.
    assert!(block_on(fake.read(":1.1")).unwrap().can_seek);
    fake.players.borrow_mut()[0].can_seek = false;
    assert_eq!(act(&fake, ":1.1", Command::Seek(1)), Err(Error::CannotSeek));
    assert!(fake.sent.borrow().is_empty());
}

#[test]
fn a_player_that_left_is_not_acted_on() {
    let fake = Fake::with(vec![player(":1.1")]);
    assert_eq!(act(&fake, ":1.9", Command::Stop), Err(Error::Gone));
    assert!(fake.sent.borrow().is_empty());
}

#[test]
fn only_the_players_that_answer_are_listed() {
    struct Half(Fake);
    impl Bus for Half {
        async fn owners(&self) -> Result<Vec<String>, Error> {
            Ok(vec![
                ":1.1".to_owned(),
                ":1.7".to_owned(),
                ":1.2".to_owned(),
            ])
        }
        async fn read(&self, owner: &str) -> Result<Player, Error> {
            self.0.read(owner).await
        }
        async fn send(&self, owner: &str, command: Command) -> Result<(), Error> {
            self.0.send(owner, command).await
        }
    }
    let half = Half(Fake::with(vec![player(":1.1"), player(":1.2")]));
    let names: Vec<String> = block_on(players_on(&half))
        .unwrap()
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, [":1.1", ":1.2"]);
}
