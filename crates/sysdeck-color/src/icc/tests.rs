use super::*;

fn long(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

/// A profile with one tag, `signature`, holding `data`.
fn profile(signature: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0; HEADER];
    bytes[36..40].copy_from_slice(b"acsp");
    bytes.extend(long(&[1]));
    bytes.extend(signature);
    let offset = (HEADER + 4 + TAG_SIZE) as u32;
    bytes.extend(long(&[offset, data.len() as u32]));
    bytes.extend(data);
    bytes
}

fn table_tag(channels: u16, entries: u16, width: u16, body: &[u8]) -> Vec<u8> {
    let mut data = b"vcgt".to_vec();
    data.extend(long(&[0, 0]));
    for field in [channels, entries, width] {
        data.extend(field.to_be_bytes());
    }
    data.extend(body);
    data
}

fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

#[test]
fn a_table_of_three_channels_is_read() {
    let body = words(&[0, 65535, 0, 32768, 0, 0]);
    let found = vcgt(&profile(b"vcgt", &table_tag(3, 2, 2, &body)))
        .unwrap()
        .unwrap();
    assert_eq!(found.sample(0, 1.0), 1.0);
    assert!((found.sample(1, 1.0) - 0.5).abs() < 0.001);
    assert_eq!(found.sample(2, 1.0), 0.0);
    assert!(
        (found.sample(0, 0.5) - 0.5).abs() < 0.001,
        "between its entries"
    );
}

#[test]
fn a_table_of_bytes_for_one_channel_is_every_channel() {
    let found = vcgt(&profile(b"vcgt", &table_tag(1, 2, 1, &[0, 255])))
        .unwrap()
        .unwrap();
    for channel in 0..3 {
        assert_eq!(
            (found.sample(channel, 0.0), found.sample(channel, 1.0)),
            (0.0, 1.0)
        );
    }
}

#[test]
fn a_formula_is_sampled() {
    let mut data = b"vcgt".to_vec();
    data.extend(long(&[0, 1]));
    for _ in 0..3 {
        // Gamma 2, from 0 to 1, as 16.16 fixed point.
        data.extend(long(&[2 << 16, 0, 1 << 16]));
    }
    let found = vcgt(&profile(b"vcgt", &data)).unwrap().unwrap();
    assert!((found.sample(0, 0.5) - 0.25).abs() < 0.01);
    assert_eq!(found.sample(1, 1.0), 1.0);
}

#[test]
fn a_profile_without_the_curve_has_none() {
    assert_eq!(vcgt(&profile(b"desc", b"anything")), Ok(None));
}

#[test]
fn what_is_not_a_profile_or_is_too_big_is_refused() {
    assert_eq!(vcgt(&[]), Err(IccError::NotAProfile));
    assert_eq!(vcgt(&[0; 200]), Err(IccError::NotAProfile));
    assert_eq!(vcgt(&vec![0; MAX_PROFILE_BYTES + 1]), Err(IccError::TooBig));
    let mut crowded = profile(b"desc", b"x");
    crowded[HEADER..HEADER + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(vcgt(&crowded), Err(IccError::NotAProfile));
}

#[test]
fn a_size_that_claims_more_than_there_is_is_an_error() {
    // 100000 entries of 3 channels, with two in the file.
    let lying = table_tag(3, u16::MAX, 2, &words(&[0, 1]));
    assert_eq!(vcgt(&profile(b"vcgt", &lying)), Err(IccError::Truncated));
    let mut outside = profile(b"vcgt", &table_tag(1, 2, 1, &[0, 255]));
    outside[HEADER + 8..HEADER + 12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(vcgt(&outside), Err(IccError::Truncated));
    let mut wraps = profile(b"vcgt", &table_tag(1, 2, 1, &[0, 255]));
    wraps[HEADER + 12..HEADER + 16].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(vcgt(&wraps), Err(IccError::Truncated));
}

#[test]
fn what_is_not_supported_is_said_so() {
    for (channels, entries, width) in [(2, 2, 2), (3, 1, 2), (3, 2, 4), (3, 0, 1)] {
        let data = table_tag(channels, entries, width, &[0; 64]);
        assert_eq!(vcgt(&profile(b"vcgt", &data)), Err(IccError::Unsupported));
    }
    let mut other = b"vcgt".to_vec();
    other.extend(long(&[0, 7]));
    assert_eq!(vcgt(&profile(b"vcgt", &other)), Err(IccError::Unsupported));
    let mut zero = b"vcgt".to_vec();
    zero.extend(long(&[0, 1]));
    zero.extend(long(&[0; 9]));
    assert_eq!(vcgt(&profile(b"vcgt", &zero)), Err(IccError::Unsupported));
}

#[test]
fn no_cut_of_a_profile_makes_it_panic() {
    let whole = profile(
        b"vcgt",
        &table_tag(3, 2, 2, &words(&[0, 65535, 0, 65535, 0, 65535])),
    );
    for end in 0..=whole.len() {
        let _ = vcgt(&whole[..end]);
    }
    for at in 0..whole.len() {
        let mut broken = whole.clone();
        broken[at] = broken[at].wrapping_add(0x80);
        let _ = vcgt(&broken);
    }
}
