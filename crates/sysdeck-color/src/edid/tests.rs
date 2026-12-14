use super::*;

/// A base block of a digital monitor of 8 bits, gamma 2.2 and the primaries of sRGB.
fn base() -> Vec<u8> {
    let mut block = vec![0_u8; BLOCK];
    block[..8].copy_from_slice(&HEADER);
    block[20] = 0x80 | 2 << 4;
    block[23] = 120;
    // Red 0.640 0.330, green 0.300 0.600, blue 0.150 0.060, white 0.3127 0.3290 as ten bits.
    let ten = |value: f32| (value * 1024.0).round() as u16;
    let points = [
        (0.640, 0.330),
        (0.300, 0.600),
        (0.150, 0.060),
        (0.3127, 0.3290),
    ];
    for (n, (x, y)) in points.iter().enumerate() {
        let (x, y) = (ten(*x), ten(*y));
        block[27 + n * 2] = (x >> 2) as u8;
        block[28 + n * 2] = (y >> 2) as u8;
        let low = ((x & 3) << 2 | (y & 3)) as u8;
        // Red and green share the byte 25, blue and white the byte 26.
        let place = if n < 2 { 25 } else { 26 };
        let shift = if n % 2 == 0 { 4 } else { 0 };
        block[place] |= low << shift;
    }
    block
}

/// An extension of CTA-861 with the data blocks in it.
fn cta(blocks: &[&[u8]]) -> Vec<u8> {
    let mut block = vec![0_u8; BLOCK];
    block[0] = 0x02;
    block[1] = 0x03;
    let mut at = 4;
    for data in blocks {
        block[at..at + data.len()].copy_from_slice(data);
        at += data.len();
    }
    block[2] = at as u8;
    block
}

/// Data block of HDR: SDR and PQ, 400 nits at most, 200 on average, 0.16 at least.
const HDR_BLOCK: [u8; 7] = [0xe6, 0x06, 0b0101, 0x01, 96, 64, 51];
/// Data block of colorimetry: BT.2020 in RGB.
const BT2020_BLOCK: [u8; 4] = [0xe3, 0x05, 0x80, 0x00];

fn edid(extension: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = base();
    if let Some(extension) = extension {
        bytes[126] = 1;
        bytes.extend(extension);
    }
    bytes
}

fn near(value: Option<f32>, expected: f32) -> bool {
    value.is_some_and(|value| (value - expected).abs() < 0.01)
}

#[test]
fn what_is_too_short_or_is_not_an_edid_or_is_too_long_is_an_error() {
    assert_eq!(parse(&[]), Err(EdidError::Short));
    assert_eq!(parse(&base()[..127]), Err(EdidError::Short));
    assert_eq!(parse(&[0xaa; 128]), Err(EdidError::NotAnEdid));
    assert_eq!(parse(&vec![0; MAX_BYTES + 1]), Err(EdidError::TooLong));
}

#[test]
fn the_base_block_says_bits_gamma_and_primaries() {
    let display = parse(&base()).unwrap();
    assert_eq!(display.bits, Some(8));
    assert!(near(display.gamma, 2.2));
    let primaries = display.primaries.unwrap();
    for (found, expected) in [
        (primaries.red, (0.640, 0.330)),
        (primaries.green, (0.300, 0.600)),
        (primaries.blue, (0.150, 0.060)),
        (primaries.white, (0.3127, 0.3290)),
    ] {
        assert!(near(Some(found.0), expected.0), "{found:?} {expected:?}");
        assert!(near(Some(found.1), expected.1), "{found:?} {expected:?}");
    }
    assert_eq!(display.hdr, None);
    assert!(!display.bt2020);
}

#[test]
fn a_monitor_that_says_nothing_of_its_panel_has_no_primaries_gamma_or_bits() {
    let mut bytes = base();
    bytes[20] = 0;
    bytes[23] = 0xff;
    bytes[25..35].fill(0);
    let display = parse(&bytes).unwrap();
    assert_eq!(
        (display.bits, display.gamma, display.primaries),
        (None, None, None)
    );
}

#[test]
fn the_block_of_hdr_says_the_curves_and_how_bright_it_gets() {
    let display = parse(&edid(Some(cta(&[&HDR_BLOCK])))).unwrap();
    let hdr = display.hdr.unwrap();
    assert!(hdr.eotfs.sdr && hdr.eotfs.pq);
    assert!(!hdr.eotfs.hlg && !hdr.eotfs.hdr_gamma);
    assert!(hdr.is_hdr());
    assert!(near(hdr.max_nits, 400.0), "{:?}", hdr.max_nits);
    assert!(near(hdr.average_nits, 200.0), "{:?}", hdr.average_nits);
    assert!(near(hdr.min_nits, 0.16), "{:?}", hdr.min_nits);
}

#[test]
fn a_monitor_with_only_the_curve_of_sdr_is_not_hdr() {
    let block: [u8; 7] = [0xe6, 0x06, 0b0001, 0x01, 0, 0, 0];
    let hdr = parse(&edid(Some(cta(&[&block])))).unwrap().hdr.unwrap();
    assert!(!hdr.is_hdr());
    assert_eq!((hdr.max_nits, hdr.average_nits), (None, None));
}

#[test]
fn hlg_is_hdr_too() {
    let block: [u8; 7] = [0xe6, 0x06, 0b1001, 0x01, 96, 0, 0];
    assert!(
        parse(&edid(Some(cta(&[&block]))))
            .unwrap()
            .hdr
            .unwrap()
            .is_hdr()
    );
}

#[test]
fn the_block_of_colorimetry_says_bt2020_and_blocks_of_other_things_are_passed() {
    // A block of audio (tag 1, three bytes) comes first and says nothing of color.
    let audio: [u8; 4] = [0x23, 0x09, 0x07, 0x07];
    let display = parse(&edid(Some(cta(&[&audio, &BT2020_BLOCK, &HDR_BLOCK])))).unwrap();
    assert!(display.bt2020);
    assert!(display.hdr.is_some_and(|hdr| hdr.is_hdr()));
}

#[test]
fn an_extension_that_is_not_cta_is_not_read() {
    let mut extension = cta(&[&HDR_BLOCK]);
    extension[0] = 0x70;
    assert_eq!(parse(&edid(Some(extension))).unwrap().hdr, None);
}

#[test]
fn a_length_that_points_past_the_end_is_not_a_panic_and_says_nothing() {
    let mut extension = cta(&[&HDR_BLOCK]);
    extension[2] = 0xff;
    extension[4] = 0xff;
    let _ = parse(&edid(Some(extension)));
    // Four blocks of 32 bytes: the last one says it holds 31 and there is no room for them in
    // the extension, so it is not read, and what could have come after it does not exist.
    let filler = [0x3f_u8; 32];
    let last = [0x3f_u8; 28];
    let extension = cta(&[&filler, &filler, &filler, &last]);
    assert!(parse(&edid(Some(extension))).unwrap().hdr.is_none());
}

#[test]
fn an_edid_cut_at_every_length_and_broken_at_every_byte_is_never_a_panic() {
    let whole = edid(Some(cta(&[&BT2020_BLOCK, &HDR_BLOCK])));
    for cut in 0..=whole.len() {
        let _ = parse(&whole[..cut]);
    }
    for place in 0..whole.len() {
        for value in [0x00, 0x01, 0x7f, 0x80, 0xe0, 0xff] {
            let mut broken = whole.clone();
            broken[place] = value;
            let _ = parse(&broken);
        }
    }
}

#[test]
fn the_code_of_luminance_doubles_every_thirty_two() {
    assert!(near(Some(nits(0)), 50.0));
    assert!(near(Some(nits(32)), 100.0));
    assert!(near(Some(nits(64)), 200.0));
    // The largest code is a little under 2^8 times 50: about 12 500 nits.
    assert!((12_500.0..12_550.0).contains(&nits(255)), "{}", nits(255));
}
