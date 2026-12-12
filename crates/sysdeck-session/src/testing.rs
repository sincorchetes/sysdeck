//! A logind that remembers what it was asked.

use std::sync::{Arc, Mutex};

use crate::{bus::Logind, model::Choice};

#[derive(Clone, Default)]
pub struct Fake {
    pub asked: Arc<Mutex<Vec<Choice>>>,
    pub cannot: Vec<Choice>,
    pub fails: bool,
}

impl Logind for Fake {
    async fn can(&self, choice: Choice) -> bool {
        !self.cannot.contains(&choice)
    }

    async fn run(&self, choice: Choice) -> Result<(), String> {
        self.asked.lock().unwrap().push(choice);
        if self.fails {
            Err("denied".to_owned())
        } else {
            Ok(())
        }
    }
}
