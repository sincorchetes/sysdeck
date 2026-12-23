//! Whatever the bytes are, reading them is a value or an error, never a panic; and what is read
//! can be written again and read back the same.

#![allow(clippy::unwrap_used)]

use sysdeck_finder_index::{Entry, Index, Kind, decode, encode};

/// A small generator that repeats, so that a failure can be found again, and that pulls in nothing.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound).unwrap()).unwrap()
    }
}

fn sample() -> Index {
    Index {
        scanned_at: 1,
        partial: false,
        skipped: 2,
        entries: ["a", "a/b", "c d/e", ".f/g", "日本/語", "x/y/z.txt"]
            .iter()
            .enumerate()
            .map(|(n, path)| Entry {
                kind: [Kind::File, Kind::Directory, Kind::Other][n % 3],
                path: (*path).to_owned(),
            })
            .collect(),
    }
}

/// What any index that is read must satisfy: it can be written and read back the same.
fn holds(index: &Index) {
    let again = decode(&encode(index).unwrap()).unwrap();
    assert_eq!(&again, index);
}

#[test]
fn bytes_of_an_index_that_are_changed_never_panic_and_what_is_read_holds() {
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
    let bytes = encode(&sample()).unwrap();
    for _ in 0..20_000 {
        let mut changed = bytes.clone();
        for _ in 0..=random.below(4) {
            let at = random.below(changed.len());
            changed[at] = u8::try_from(random.next() & 0xff).unwrap();
        }
        match random.below(4) {
            0 => changed.truncate(random.below(changed.len() + 1)),
            1 => changed.push(u8::try_from(random.next() & 0xff).unwrap()),
            _ => {}
        }
        if let Ok(index) = decode(&changed) {
            holds(&index);
        }
    }
}

#[test]
fn bytes_that_are_no_index_at_all_are_an_error() {
    let mut random = Xorshift(0xD1B5_4A32_D192_ED03);
    for _ in 0..5_000 {
        let length = random.below(200);
        let bytes: Vec<u8> = (0..length)
            .map(|_| u8::try_from(random.next() & 0xff).unwrap())
            .collect();
        assert!(decode(&bytes).is_err());
    }
}

#[test]
fn a_header_that_is_right_over_bytes_that_are_not_never_panics() {
    let mut random = Xorshift(0x2545_F491_4F6C_DD1D);
    let header = &encode(&Index::default()).unwrap()[..24];
    for _ in 0..10_000 {
        let mut bytes = header.to_vec();
        bytes.extend_from_slice(
            &u32::try_from(random.next() & 0xffff_ffff)
                .unwrap()
                .to_le_bytes(),
        );
        let length = random.below(120);
        bytes.extend((0..length).map(|_| u8::try_from(random.next() & 0xff).unwrap()));
        if let Ok(index) = decode(&bytes) {
            holds(&index);
        }
    }
}
