//! The commits that wait for their picture, bounded: a program that never finishes one
//! must not make us hold descriptors without end.

/// The most commits of one program that can wait at once.
pub const PER_CLIENT: usize = 64;
/// The most of all programs together.
pub const IN_ALL: usize = 512;

struct Wait<C, T> {
    number: u64,
    client: C,
    source: T,
}

/// `C` tells programs apart and `T` is what to take out of the event loop to stop waiting.
pub struct Waiting<C, T> {
    waits: Vec<Wait<C, T>>,
    next: u64,
}

impl<C: PartialEq, T> Default for Waiting<C, T> {
    fn default() -> Self {
        Self {
            waits: Vec::new(),
            next: 0,
        }
    }
}

impl<C: PartialEq, T> Waiting<C, T> {
    pub fn has_room(&self, client: &C) -> bool {
        let own = self.waits.iter().filter(|wait| wait.client == *client);
        self.waits.len() < IN_ALL && own.count() < PER_CLIENT
    }

    /// A number to name a wait by before it is added.
    pub fn number(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1);
        self.next
    }

    pub fn add(&mut self, number: u64, client: C, source: T) {
        self.waits.push(Wait {
            number,
            client,
            source,
        });
    }

    pub fn finished(&mut self, number: u64) {
        self.waits.retain(|wait| wait.number != number);
    }

    /// Forgets the waits of the programs that are gone and returns their sources.
    pub fn abandoned(&mut self, gone: impl Fn(&C) -> bool) -> Vec<T> {
        let (left, kept) = std::mem::take(&mut self.waits)
            .into_iter()
            .partition(|wait| gone(&wait.client));
        self.waits = kept;
        Vec::into_iter(left).map(|wait| wait.source).collect()
    }
}

#[cfg(test)]
mod tests;
