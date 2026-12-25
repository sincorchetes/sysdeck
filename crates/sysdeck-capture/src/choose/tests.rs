use super::*;

#[test]
fn the_four_formats_have_the_codes_of_drm() {
    let code = |name: &[u8; 4]| u32::from_le_bytes(*name);
    assert_eq!(XRGB8888, code(b"XR24"));
    assert_eq!(ARGB8888, code(b"AR24"));
    assert_eq!(XBGR8888, code(b"XB24"));
    assert_eq!(ABGR8888, code(b"AB24"));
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
