use super::*;

/// What a test derives with: the least the library takes, so that a test is not slow.
pub(crate) const LIGHT: Params = Params {
    memory_kib: 8,
    passes: 1,
    lanes: 1,
};

fn key(byte: u8) -> Key {
    Zeroizing::new([byte; KEY_LEN])
}

#[test]
fn what_is_random_is_not_the_same_twice_and_has_the_length_asked() {
    let one: [u8; 32] = random().unwrap();
    let two: [u8; 32] = random().unwrap();
    assert_ne!(one, two);
    assert_ne!(one, [0; 32]);
    assert_eq!(random::<5>().unwrap().len(), 5);
}

#[test]
fn a_key_is_the_same_for_the_same_password_and_salt_and_different_for_any_change() {
    let salt = [7_u8; SALT_LEN];
    let base = derive(b"correct horse", &salt, LIGHT).unwrap();
    assert_eq!(*base, *derive(b"correct horse", &salt, LIGHT).unwrap());
    assert_ne!(
        *base,
        *derive(b"correct horsf", &salt, LIGHT).unwrap(),
        "the password"
    );
    assert_ne!(
        *base,
        *derive(b"correct horse", &[8; SALT_LEN], LIGHT).unwrap(),
        "the salt"
    );
    let more = Params { passes: 2, ..LIGHT };
    assert_ne!(
        *base,
        *derive(b"correct horse", &salt, more).unwrap(),
        "the passes"
    );
    let bigger = Params {
        memory_kib: 16,
        ..LIGHT
    };
    assert_ne!(
        *base,
        *derive(b"correct horse", &salt, bigger).unwrap(),
        "the memory"
    );
}

#[test]
fn a_password_may_be_empty_long_or_not_text() {
    let salt = [1_u8; SALT_LEN];
    for password in [&b""[..], &[0xff, 0xfe, 0x00], &[b'x'; 10_000]] {
        assert!(derive(password, &salt, LIGHT).is_ok());
    }
}

#[test]
fn parameters_outside_what_is_taken_are_refused_before_anything_is_spent() {
    let salt = [1_u8; SALT_LEN];
    let refused = [
        Params {
            memory_kib: 7,
            ..LIGHT
        },
        Params {
            memory_kib: MAX_MEMORY_KIB + 1,
            ..LIGHT
        },
        Params { passes: 0, ..LIGHT },
        Params {
            passes: MAX_PASSES + 1,
            ..LIGHT
        },
        Params { lanes: 0, ..LIGHT },
        Params {
            lanes: MAX_LANES + 1,
            ..LIGHT
        },
        Params {
            memory_kib: 8,
            lanes: 2,
            ..LIGHT
        },
    ];
    for params in refused {
        assert!(!params.is_taken(), "{params:?}");
        assert_eq!(
            derive(b"x", &salt, params).err(),
            Some(Error::Params),
            "{params:?}"
        );
    }
    let edge = Params {
        memory_kib: MAX_MEMORY_KIB,
        passes: MAX_PASSES,
        lanes: MAX_LANES,
    };
    assert!(edge.is_taken());
    assert!(Params::default().is_taken());
    assert_eq!(
        (
            Params::default().memory_kib,
            Params::default().passes,
            Params::default().lanes
        ),
        (65_536, 3, 1)
    );
}

#[test]
fn what_is_sealed_is_opened_with_the_same_key_nonce_and_aad_and_with_nothing_else() {
    let nonce = [3_u8; NONCE_LEN];
    let sealed = seal(&key(1), &nonce, b"header", b"the secret").unwrap();
    assert_eq!(sealed.len(), b"the secret".len() + TAG_LEN);
    assert!(
        !sealed.windows(10).any(|w| w == b"the secret"),
        "not in plain"
    );
    assert_eq!(
        &**open(&key(1), &nonce, b"header", &sealed).unwrap(),
        b"the secret"
    );
    assert_eq!(
        open(&key(2), &nonce, b"header", &sealed).err(),
        Some(Error::Open),
        "the key"
    );
    assert_eq!(
        open(&key(1), &[4; NONCE_LEN], b"header", &sealed).err(),
        Some(Error::Open),
        "the nonce"
    );
    assert_eq!(
        open(&key(1), &nonce, b"headeR", &sealed).err(),
        Some(Error::Open),
        "the aad"
    );
}

#[test]
fn a_changed_or_cut_text_is_never_opened() {
    let nonce = [3_u8; NONCE_LEN];
    let sealed = seal(&key(1), &nonce, b"", b"some text to protect").unwrap();
    for at in 0..sealed.len() {
        let mut changed = sealed.clone();
        changed[at] ^= 1;
        assert_eq!(
            open(&key(1), &nonce, b"", &changed).err(),
            Some(Error::Open),
            "byte {at}"
        );
    }
    for cut in 0..sealed.len() {
        assert_eq!(
            open(&key(1), &nonce, b"", &sealed[..cut]).err(),
            Some(Error::Open),
            "cut {cut}"
        );
    }
    assert_eq!(
        open(&key(1), &nonce, b"", &[sealed.clone(), vec![0]].concat()).err(),
        Some(Error::Open)
    );
}

#[test]
fn nothing_can_be_sealed_to_the_same_bytes_with_another_nonce() {
    let a = seal(&key(1), &[1; NONCE_LEN], b"", b"same text").unwrap();
    let b = seal(&key(1), &[2; NONCE_LEN], b"", b"same text").unwrap();
    assert_ne!(a, b);
    let empty = seal(&key(1), &[1; NONCE_LEN], b"", b"").unwrap();
    assert_eq!(empty.len(), TAG_LEN);
    assert!(
        open(&key(1), &[1; NONCE_LEN], b"", &empty)
            .unwrap()
            .is_empty()
    );
}
