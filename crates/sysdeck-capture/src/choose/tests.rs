use super::*;

fn bytes(numbers: &[u64]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_ne_bytes()).collect()
}

#[test]
fn the_four_formats_have_the_codes_of_drm() {
    let code = |name: &[u8; 4]| u32::from_le_bytes(*name);
    assert_eq!(XRGB8888, code(b"XR24"));
    assert_eq!(ARGB8888, code(b"AR24"));
    assert_eq!(XBGR8888, code(b"XB24"));
    assert_eq!(ABGR8888, code(b"AB24"));
}

#[test]
fn modifiers_are_read_as_numbers() {
    assert_eq!(
        modifiers_of(&bytes(&[0, 7, u64::MAX])),
        vec![0, 7, u64::MAX]
    );
    assert!(modifiers_of(&[]).is_empty());
}

#[test]
fn a_list_that_is_not_whole_numbers_is_nothing() {
    let mut broken = bytes(&[1, 2]);
    broken.pop();
    assert!(modifiers_of(&broken).is_empty());
}

#[test]
fn the_modifiers_are_cut_at_the_most() {
    let many: Vec<u64> = (0..(MOST_MODIFIERS as u64 + 10)).collect();
    assert_eq!(modifiers_of(&bytes(&many)).len(), MOST_MODIFIERS);
}

#[test]
fn a_device_is_eight_bytes() {
    assert_eq!(device_of(&226u64.to_ne_bytes()), Some(226));
    assert_eq!(device_of(&[1, 2, 3]), None);
    assert_eq!(device_of(&[]), None);
}

#[test]
fn an_offer_is_kept_once_and_only_with_modifiers_and_room() {
    let mut offers = Vec::new();
    keep(&mut offers, XRGB8888, vec![0]);
    keep(&mut offers, XRGB8888, vec![1]);
    keep(&mut offers, ARGB8888, Vec::new());
    assert_eq!(
        offers,
        vec![Offer {
            format: XRGB8888,
            modifiers: vec![0]
        }]
    );
    for format in 0..(MOST_FORMATS as u32 * 2) {
        keep(&mut offers, format, vec![0]);
    }
    assert_eq!(offers.len(), MOST_FORMATS);
}

#[test]
fn the_format_with_no_alpha_is_liked_best() {
    let offer = |format| Offer {
        format,
        modifiers: vec![0],
    };
    let offers = [offer(ARGB8888), offer(XBGR8888), offer(XRGB8888)];
    assert_eq!(best(&offers).map(|o| o.format), Some(XRGB8888));
    assert_eq!(best(&offers[..2]).map(|o| o.format), Some(XBGR8888));
    assert_eq!(best(&offers[..1]).map(|o| o.format), Some(ARGB8888));
    assert!(best(&[offer(0x1234)]).is_none());
    assert!(best(&[]).is_none());
}

#[test]
fn only_a_size_that_is_a_screen_is_sane() {
    assert!(sane(1920, 1080));
    assert!(sane(16_384, 16_384));
    assert!(!sane(0, 1080));
    assert!(!sane(1920, 0));
    assert!(!sane(16_385, 16_384));
    assert!(!sane(u32::MAX, u32::MAX));
}
