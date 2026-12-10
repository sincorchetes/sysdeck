use super::*;

/// A fixed sequence of inputs (xorshift), so a failure can be repeated.
fn inputs(count: usize) -> impl Iterator<Item = Vec<u8>> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    (0..count).map(move |_| (0..256).map(|_| next().to_le_bytes()[0]).collect())
}

#[test]
fn the_harness_reaches_both_a_success_and_a_refusal() {
    // Miri is some hundred times slower.
    let count = if cfg!(miri) { 40 } else { 2000 };

    let codes: Vec<c_int> = inputs(count).map(|data| run(&data)).collect();

    assert!(codes.contains(&PAM_SUCCESS));
    assert!(codes.contains(&PAM_CONV_ERR));
}

#[test]
fn an_empty_input_is_a_call_that_is_refused() {
    assert_eq!(run(&[]), PAM_CONV_ERR);
}
