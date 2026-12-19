//! The error of the daemon: the text that is kept is bounded and has no control characters.

#![no_main]

use libfuzzer_sys::fuzz_target;
use sysdeck_libvirt_rpc::RemoteError;

fuzz_target!(|data: &[u8]| {
    if let Ok(error) = RemoteError::decode(data) {
        assert!(error.message.len() <= 4096 * 4);
        assert!(!error.message.chars().any(char::is_control));
    }
});
