//! What the header of a KDBX file asks of the key derivation, read before anything is derived.
//! The `keepass` crate does what the header says (an Argon2 with 4 TiB of memory, an AES-KDF with
//! 2^64 rounds), and a file from outside decides those numbers, so they are bounded here and a
//! file that asks for more is refused. Nothing in this file touches a secret.

use sysdeck_vault::limits::MAX_MEMORY_KIB;

use crate::Error;

/// The first four bytes of every KDBX file, and the next four (KDBX, not KDB 1).
pub(super) const MAGIC: [u8; 8] = [0x03, 0xD9, 0xA2, 0x9A, 0x67, 0xFB, 0x4B, 0xB5];

/// Most rounds of AES-KDF: about ten seconds of work on a machine with AES instructions, and
/// more than KeePassXC picks for a five second target.
pub(super) const MAX_AES_ROUNDS: u64 = 1_000_000_000;
/// Most passes of Argon2. The vault takes 10; KeePassXC asks for more when the target time is
/// long, so the bound is on the work (see [`MAX_WORK_MIB_PASSES`]) and this one only stops
/// nonsense.
pub(super) const MAX_PASSES: u64 = 100;
/// Most memory times passes: 4 GiB of hashing, some ten seconds.
pub(super) const MAX_WORK_MIB_PASSES: u64 = 4096;
/// Most lanes. The vault takes 4, but KeePassXC picks one per thread of the machine that wrote
/// the file; a lane costs a thread and no memory.
pub(super) const MAX_LANES: u64 = 32;
/// More memory than this (128 MiB, what the export of the keyring uses) or more lanes than
/// [`HEAVY_LANES`] is a file the user is asked about. It is below the bound of the vault
/// (256 MiB), which no file can pass, so a larger line would never be reached.
pub const HEAVY_MEMORY_KIB: u64 = 128 * 1024;
/// More lanes than this (twice what the vault takes).
pub const HEAVY_LANES: u64 = 8;
/// Most fields of the header, and entries of a dictionary: a real file has about ten.
const MAX_ITEMS: usize = 64;

const AES_KDF_V4: [u8; 16] = [
    0xC9, 0xD9, 0xF3, 0x9A, 0x62, 0x8A, 0x44, 0x60, 0xBF, 0x74, 0x0D, 0x08, 0xC1, 0x8A, 0x4F, 0xEA,
];
const AES_KDF_V3: [u8; 16] = [
    0x7C, 0x02, 0xBB, 0x82, 0x79, 0xA7, 0x4A, 0xC0, 0x92, 0x7D, 0x11, 0x4A, 0x00, 0x64, 0x82, 0x38,
];
const ARGON2D: [u8; 16] = [
    0xEF, 0x63, 0x6D, 0xDF, 0x8C, 0x29, 0x44, 0x4B, 0x91, 0xF7, 0xA9, 0xA4, 0x03, 0xE3, 0x0A, 0x0C,
];
const ARGON2ID: [u8; 16] = [
    0x9E, 0x29, 0x8B, 0x19, 0x56, 0xDB, 0x47, 0x73, 0xB2, 0x3D, 0xFC, 0x3E, 0xC6, 0xF0, 0xA1, 0xE6,
];

fn too_much(what: &str) -> Error {
    Error::Malformed(format!("the key derivation asks for too much ({what})"))
}

fn short() -> Error {
    Error::Malformed("the header ends before it should".into())
}

/// A cursor over the bytes of the header; it never reads past the end.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Error> {
        if count > self.0.len() {
            return Err(short());
        }
        let (taken, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(taken)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn byte(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }
}

/// What the key derivation of a header is told, as far as it costs something.
#[derive(Default)]
struct Costs {
    uuid: Option<Vec<u8>>,
    memory_bytes: Option<u64>,
    passes: Option<u64>,
    lanes: Option<u64>,
    rounds: Option<u64>,
}

/// What the key derivation of a file takes, as far as the user may want to know before it runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Derivation {
    /// KiB of memory (0 when it takes none worth the name, as AES-KDF).
    pub memory_kib: u64,
    /// Lanes of Argon2 (0 for AES-KDF).
    pub lanes: u64,
}

impl Derivation {
    /// Above the usual profile of the vault: the file is still inside the bounds, but it asks for
    /// more than the user is likely to expect, and is shown to them first.
    pub fn is_heavy(&self) -> bool {
        self.memory_kib > HEAVY_MEMORY_KIB || self.lanes > HEAVY_LANES
    }
}

/// Refuses a file whose header asks for more than the bounds above, and says what its
/// derivation will take.
pub(super) fn check(bytes: &[u8]) -> Result<Derivation, Error> {
    let mut cursor = Cursor(bytes.get(MAGIC.len()..).ok_or_else(short)?);
    let _minor = cursor.u16()?;
    let major = cursor.u16()?;
    if !(3..=4).contains(&major) {
        return Err(Error::Malformed(format!(
            "KDBX version {major} is not read"
        )));
    }
    let mut derivation = Derivation::default();
    for _ in 0..MAX_ITEMS {
        let id = cursor.byte()?;
        let size = if major == 3 {
            usize::from(cursor.u16()?)
        } else {
            usize::try_from(cursor.u32()?).map_err(|_| short())?
        };
        let data = cursor.take(size)?;
        match (major, id) {
            (_, 0) => return Ok(derivation),
            (3, 6) => {
                check_costs(&Costs {
                    rounds: Some(u64::from_le_bytes(data.try_into().map_err(|_| short())?)),
                    ..Costs::default()
                })?;
            }
            (4, 11) => derivation = check_costs(&dictionary(data)?)?,
            _ => {}
        }
    }
    Err(too_much("fields of the header"))
}

/// The numbers of a variant dictionary that matter (`$UUID`, `M`, `I`, `P`, `R`).
fn dictionary(data: &[u8]) -> Result<Costs, Error> {
    let mut cursor = Cursor(data);
    if cursor.u16()? >> 8 != 1 {
        return Err(Error::Malformed(
            "the key derivation is not a version 1 dictionary".into(),
        ));
    }
    let mut costs = Costs::default();
    for _ in 0..MAX_ITEMS {
        let kind = cursor.byte()?;
        if kind == 0 {
            return Ok(costs);
        }
        let name_size = usize::try_from(cursor.u32()?).map_err(|_| short())?;
        let name = cursor.take(name_size)?;
        let value_size = usize::try_from(cursor.u32()?).map_err(|_| short())?;
        let value = cursor.take(value_size)?;
        match (name, kind) {
            (b"$UUID", 0x42) => costs.uuid = Some(value.to_vec()),
            (b"M", 0x05) => costs.memory_bytes = Some(number(value)?),
            (b"I", 0x05) => costs.passes = Some(number(value)?),
            (b"R", 0x05) => costs.rounds = Some(number(value)?),
            (b"P", 0x04) => costs.lanes = Some(number(value)?),
            _ => {}
        }
    }
    Err(too_much("entries of the key derivation"))
}

/// A 32 or 64 bit number of a dictionary, as 64 bits.
fn number(value: &[u8]) -> Result<u64, Error> {
    match value.len() {
        4 => Ok(u64::from(u32::from_le_bytes(
            value.try_into().map_err(|_| short())?,
        ))),
        8 => Ok(u64::from_le_bytes(value.try_into().map_err(|_| short())?)),
        _ => Err(Error::Malformed(
            "a number of the key derivation has no size".into(),
        )),
    }
}

/// The KiB of memory the derivation takes, after the bounds.
fn check_costs(costs: &Costs) -> Result<Derivation, Error> {
    if costs.rounds.is_some_and(|rounds| rounds > MAX_AES_ROUNDS) {
        return Err(too_much("rounds"));
    }
    match costs.uuid.as_deref() {
        Some(uuid) if uuid == ARGON2D || uuid == ARGON2ID => check_argon2(costs),
        Some(uuid) if uuid == AES_KDF_V4 || uuid == AES_KDF_V3 => Ok(Derivation::default()),
        Some(_) => Err(Error::Malformed(
            "the key derivation is not one that is known".into(),
        )),
        None => Ok(Derivation::default()),
    }
}

fn check_argon2(costs: &Costs) -> Result<Derivation, Error> {
    let memory_kib = costs.memory_bytes.ok_or_else(short)? / 1024;
    let (passes, lanes) = (
        costs.passes.ok_or_else(short)?,
        costs.lanes.ok_or_else(short)?,
    );
    if memory_kib > u64::from(MAX_MEMORY_KIB) {
        return Err(too_much("memory"));
    }
    if passes > MAX_PASSES {
        return Err(too_much("passes"));
    }
    if lanes > MAX_LANES {
        return Err(too_much("lanes"));
    }
    if memory_kib / 1024 * passes > MAX_WORK_MIB_PASSES {
        return Err(too_much("memory times passes"));
    }
    Ok(Derivation { memory_kib, lanes })
}
