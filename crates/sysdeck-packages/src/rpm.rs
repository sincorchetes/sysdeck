//! Whether an rpm carries a signature at all. dnf says the same of a package nothing signs, of
//! one signed with a key that is not imported and of one whose signature is wrong; only the
//! first may be passed over, and the file itself says which it is. The file is untrusted: only
//! its lead and the index of its signature header are read, and what is not understood counts
//! as signed.

use std::{fs::File, io::Read};

const LEAD: usize = 96;
const LEAD_MAGIC: [u8; 4] = [0xed, 0xab, 0xee, 0xdb];
const HEADER_MAGIC: [u8; 4] = [0x8e, 0xad, 0xe8, 0x01];
const ENTRY: usize = 16;
const MOST_ENTRIES: u32 = 1024;
/// The tags of the signature header that are signatures (the others are digests and sizes):
/// DSA and RSA of the header, `OpenPGP`, and the old PGP, PGP5 and GPG of header and payload.
const SIGNATURES: [u32; 6] = [267, 268, 278, 1002, 1003, 1005];

fn number(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?))
}

/// `None` when what is read is not an rpm that can be understood.
fn signed(mut rpm: impl Read) -> Option<bool> {
    let mut start = [0; LEAD + 16];
    rpm.read_exact(&mut start).ok()?;
    let (lead, header) = start.split_at(LEAD);
    if lead[..4] != LEAD_MAGIC || header[..4] != HEADER_MAGIC {
        return None;
    }
    let entries = number(&header[8..])?;
    if entries > MOST_ENTRIES {
        return None;
    }
    let mut index = vec![0; usize::try_from(entries).ok()? * ENTRY];
    rpm.read_exact(&mut index).ok()?;
    Some(
        index
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .filter_map(|entry| number(entry))
            .any(|tag| SIGNATURES.contains(&tag)),
    )
}

/// Whether the file at `path` is an rpm that nothing signs.
pub fn unsigned(path: &str) -> bool {
    File::open(path).ok().and_then(signed) == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lead and a signature header with these tags.
    fn rpm(tags: &[u32]) -> Vec<u8> {
        let mut bytes = LEAD_MAGIC.to_vec();
        bytes.resize(LEAD, 0);
        bytes.extend(HEADER_MAGIC);
        bytes.extend([0; 4]);
        bytes.extend(u32::try_from(tags.len()).unwrap().to_be_bytes());
        bytes.extend([0; 4]);
        for tag in tags {
            bytes.extend(tag.to_be_bytes());
            bytes.extend([0; ENTRY - 4]);
        }
        bytes
    }

    #[test]
    fn digests_are_not_a_signature_and_any_signature_is() {
        assert_eq!(signed(rpm(&[269, 273, 1000, 1004]).as_slice()), Some(false));
        for tag in SIGNATURES {
            assert_eq!(signed(rpm(&[273, tag]).as_slice()), Some(true), "{tag}");
        }
    }

    #[test]
    fn what_is_not_understood_is_not_taken_as_unsigned() {
        let mut huge = rpm(&[]);
        huge[LEAD + 8..LEAD + 12].copy_from_slice(&u32::MAX.to_be_bytes());
        let cut = rpm(&[273]);
        for bad in [b"not an rpm".to_vec(), huge, cut[..cut.len() - 1].to_vec()] {
            assert_eq!(signed(bad.as_slice()), None);
        }
        assert!(!unsigned("/nonexistent.rpm"));
    }
}
