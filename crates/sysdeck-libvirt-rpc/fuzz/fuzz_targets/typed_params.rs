//! The typed parameters of the bulk stats: at most `MAX_PARAMS`, every name and text bounded.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::{
    typed_param::{MAX_PARAMS, read_list},
    xdr::Reader,
};

fuzz_target!(|data: &[u8]| {
    if let Ok(params) = read_list(&mut Reader::new(data)) {
        assert!(params.len() <= MAX_PARAMS);
        assert!(params.iter().all(|p| p.field.len() <= 256));
    }
});
