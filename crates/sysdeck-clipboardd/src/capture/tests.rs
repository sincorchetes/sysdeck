use super::*;

fn pick(mime: &str, image: bool) -> Pick {
    Pick {
        mime: mime.into(),
        image,
        limit: 1 << 20,
    }
}

fn bytes(data: &[u8]) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(data.to_vec())
}

#[test]
fn a_text_is_kept_if_it_is_utf8() {
    let text = content_of(&pick("text/plain", false), bytes("héllo".as_bytes()));
    assert_eq!(
        text,
        Some(Content::Text(Zeroizing::new("héllo".to_owned())))
    );
    assert_eq!(
        content_of(&pick("text/plain", false), bytes(&[0xff, 0xfe, 0x41])),
        None
    );
}

#[test]
fn nothing_is_not_kept() {
    assert_eq!(content_of(&pick("text/plain", false), bytes(b"")), None);
    assert_eq!(content_of(&pick("image/png", true), bytes(b"")), None);
}

#[test]
fn an_image_is_kept_if_it_starts_like_its_type() {
    let png = [&PNG[..], b"rest"].concat();
    let kept = content_of(&pick("image/png", true), bytes(&png)).unwrap();
    assert!(matches!(&kept, Content::Image { mime, .. } if mime == "image/png"));
    assert!(content_of(&pick("image/png", true), bytes(b"GIF89a")).is_none());
    assert!(content_of(&pick("image/jpeg", true), bytes(&[0xff, 0xd8, 0xff, 0xe0])).is_some());
    assert!(content_of(&pick("image/jpeg", true), bytes(&PNG)).is_none());
    let webp = [&b"RIFF"[..], &[0, 0, 0, 0], b"WEBP", b"x"].concat();
    assert!(content_of(&pick("image/webp", true), bytes(&webp)).is_some());
    assert!(content_of(&pick("image/webp", true), bytes(b"RIFF....WEBP")).is_none());
    assert!(content_of(&pick("image/tiff", true), bytes(&PNG)).is_none());
}
