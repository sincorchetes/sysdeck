use super::*;

#[test]
fn random_bytes_never_panic() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..20_000 {
        let len = (next() % 200) as usize;
        let mut bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        if round % 2 == 0 && bytes.len() > 8 {
            bytes[..8].copy_from_slice(&[1, 1, 0, 0x0B, 0, 0, 0, 1]);
            bytes[8] = 1;
        }
        let _ = decode(&bytes);
    }
}

#[test]
fn flipping_any_byte_of_a_valid_message_never_panics() {
    let value = Value::Collection(vec![Member {
        name: "n".into(),
        values: vec![Value::Integer(1)],
    }]);
    let valid = encode(&message(vec![Group::new(
        GroupKind::Printer,
        vec![
            Attribute::keywords("k", &["a", "b"]),
            Attribute::single("c", value),
        ],
    )]))
    .unwrap();
    for index in 0..valid.len() {
        for flip in [0x01, 0x80, 0xFF] {
            let mut bytes = valid.clone();
            bytes[index] ^= flip;
            let _ = decode(&bytes);
        }
    }
}
