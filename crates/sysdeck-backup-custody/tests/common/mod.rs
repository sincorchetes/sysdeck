//! A repository folder, a console that is a script, and the fakes.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;

use sysdeck_backup_capture::Paths;
use sysdeck_backup_custody::{Console, Layout};
use sysdeck_backup_key::FakeRandom;
use sysdeck_testutil::TempDir;

pub struct World {
    pub dir: TempDir,
    pub layout: Layout,
}

impl World {
    pub fn new() -> Self {
        let dir = TempDir::new("custody");
        let at = |name: &str| dir.path().join(name);
        fs::write(at("repository"), at("repo").to_str().unwrap()).unwrap();
        let paths = Paths {
            repository: at("repository"),
            pin: at("pin"),
            recovery: at("recovery"),
            key: at("unused-key"),
            volumes: at("volumes"),
            mount_root: at("mnt"),
            exclude: at("exclude"),
            restore_root: at("restores"),
        };
        let layout = Layout {
            paths,
            credential: at("repokey.cred"),
            sealing: at("sealing"),
            owner: None,
            legacy_key: at("plain-key"),
        };
        Self { dir, layout }
    }

    pub fn repo_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("repo")
    }
}

/// Bytes that are all different for a while, so that two keys made from them are not the same.
pub fn random() -> FakeRandom {
    let bytes: Vec<u8> = (0..=255u8).collect();
    FakeRandom::new(&bytes)
}

/// How the person answers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    Right,
    /// The first try is wrong and the second is right.
    WrongThenRight,
    AlwaysWrong,
    /// There is nobody at the terminal.
    Nobody,
}

/// A console that reads the recovery key off what it was told, as a person reads the paper, and
/// answers the groups that are asked.
pub struct Script {
    pub said: Vec<String>,
    pub asked: usize,
    pub answers: Answers,
}

impl Script {
    pub fn new(answers: Answers) -> Self {
        Self {
            said: Vec::new(),
            asked: 0,
            answers,
        }
    }

    /// The recovery key that was shown: the line with seven dashes.
    pub fn shown_key(&self) -> Option<String> {
        self.said
            .iter()
            .map(|l| l.trim().to_owned())
            .find(|l| l.len() == 47 && l.matches('-').count() == 7)
    }
}

impl Console for Script {
    fn tell(&mut self, text: &str) {
        self.said.push(text.to_owned());
    }

    fn ask(&mut self, prompt: &str) -> Option<String> {
        self.asked += 1;
        if self.answers == Answers::Nobody {
            return None;
        }
        let position: usize = prompt
            .split_whitespace()
            .find_map(|word| word.parse().ok())
            .unwrap();
        // Two prompts for each try.
        let try_number = (self.asked - 1) / 2;
        let wrong = self.answers == Answers::AlwaysWrong
            || (self.answers == Answers::WrongThenRight && try_number == 0);
        if wrong {
            return Some("00000".to_owned());
        }
        let key = self.shown_key().unwrap();
        Some(key.split('-').nth(position - 1).unwrap().to_lowercase())
    }
}
