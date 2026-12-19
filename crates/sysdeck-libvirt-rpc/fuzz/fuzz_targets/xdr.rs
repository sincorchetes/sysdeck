//! The reader of XDR, driven by the first bytes: each one chooses what to read next from the rest.
//! Whatever is read is within the bound that was asked for.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::xdr::Reader;

fuzz_target!(|data: &[u8]| {
    let Some((script, rest)) = data.split_at_checked(data.len().min(16)) else {
        return;
    };
    let mut reader = Reader::new(rest);
    for step in script {
        match step % 9 {
            0 => drop(reader.u32()),
            1 => drop(reader.i32()),
            2 => drop(reader.u64()),
            3 => drop(reader.bool()),
            4 => drop(reader.fixed::<16>()),
            5 => {
                if let Ok(bytes) = reader.opaque("blob", 64) {
                    assert!(bytes.len() <= 64);
                }
            }
            6 => {
                if let Ok(text) = reader.string("text", 64) {
                    assert!(text.len() <= 64 && !text.contains('\0'));
                }
            }
            7 => {
                if let Ok(count) = reader.count("items", 100, 4) {
                    assert!(count <= 100 && count * 4 <= rest.len());
                }
            }
            _ => drop(reader.optional(|r| r.u32())),
        }
    }
    let _ = reader.finish();
});
