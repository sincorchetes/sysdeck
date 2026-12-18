//! Truncations and byte flips of the example profiles: whatever comes out, nothing panics.

mod common;

use common::{GPU, LINUX, WINDOWS11, host};
use sysdeck_machine_spec::load;

#[test]
fn byte_flips_and_truncations_never_panic() {
    for text in [WINDOWS11, LINUX, GPU] {
        let bytes = text.as_bytes();
        for cut in 0..bytes.len() {
            let _ = load(&bytes[..cut], &host());
        }
        for at in (0..bytes.len()).step_by(3) {
            for byte in [0u8, b'"', b'[', b']', b'=', b'\n', b'{', b'-', 0xff, b'0'] {
                let mut copy = bytes.to_vec();
                copy[at] = byte;
                let _ = load(&copy, &host());
            }
        }
    }
}
