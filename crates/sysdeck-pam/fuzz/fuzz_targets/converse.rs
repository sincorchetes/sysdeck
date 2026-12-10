//! The callback PAM calls, under arbitrary arrays of messages. What is checked is in
//! `sysdeck-pam/src/converse/fuzzing.rs`.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| sysdeck_pam::fuzz_converse(data));
