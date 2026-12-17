use super::*;

const SHA1: &[u8] = b"12345678901234567890";
const SHA256: &[u8] = b"12345678901234567890123456789012";
const SHA512: &[u8] = b"1234567890123456789012345678901234567890123456789012345678901234";

#[test]
fn the_codes_of_the_counter_are_those_of_rfc_4226() {
    let totp = Totp::new(SHA1, Algorithm::Sha1, 6, 30).unwrap();
    let expected = [
        "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583", "399871",
        "520489",
    ];
    for (counter, code) in expected.iter().enumerate() {
        assert_eq!(totp.hotp(counter as u64), *code, "counter {counter}");
    }
}

#[test]
fn the_codes_of_the_time_are_those_of_rfc_6238_for_each_algorithm() {
    let times = [
        59_u64,
        1_111_111_109,
        1_111_111_111,
        1_234_567_890,
        2_000_000_000,
        20_000_000_000,
    ];
    let tables: [(&[u8], Algorithm, [&str; 6]); 3] = [
        (
            SHA1,
            Algorithm::Sha1,
            [
                "94287082", "07081804", "14050471", "89005924", "69279037", "65353130",
            ],
        ),
        (
            SHA256,
            Algorithm::Sha256,
            [
                "46119246", "68084774", "67062674", "91819424", "90698825", "77737706",
            ],
        ),
        (
            SHA512,
            Algorithm::Sha512,
            [
                "90693936", "25091201", "99943326", "93441116", "38618901", "47863826",
            ],
        ),
    ];
    for (secret, algorithm, codes) in tables {
        let totp = Totp::new(secret, algorithm, 8, 30).unwrap();
        for (time, code) in times.iter().zip(codes) {
            assert_eq!(totp.code(*time), code, "{algorithm:?} at {time}");
        }
    }
}

#[test]
fn a_code_keeps_its_leading_zeros_and_its_number_of_digits() {
    let totp = Totp::new(SHA1, Algorithm::Sha1, 8, 30).unwrap();
    assert_eq!(totp.code(1_111_111_109), "07081804");
    let six = Totp::new(SHA1, Algorithm::Sha1, 6, 30).unwrap();
    assert!((0..200).all(|counter| six.hotp(counter).len() == 6));
}

#[test]
fn how_long_a_code_lasts_goes_from_one_to_the_period() {
    let totp = Totp::new(SHA1, Algorithm::Sha1, 6, 30).unwrap();
    assert_eq!(totp.remaining(0), 30);
    assert_eq!(totp.remaining(1), 29);
    assert_eq!(totp.remaining(29), 1);
    assert_eq!(totp.remaining(30), 30);
    let long = Totp::new(SHA1, Algorithm::Sha1, 6, 120).unwrap();
    assert_eq!(long.remaining(119), 1);
    assert_eq!(totp.code(0), totp.code(29));
    assert_ne!(totp.code(29), totp.code(30));
}

#[test]
fn what_is_outside_what_is_taken_is_refused() {
    let ok =
        |secret: &[u8], digits, period| Totp::new(secret, Algorithm::Sha1, digits, period).err();
    assert_eq!(ok(&[1; MIN_SECRET - 1], 6, 30), Some(Error::Secret));
    assert_eq!(ok(&[1; MAX_SECRET + 1], 6, 30), Some(Error::Secret));
    assert_eq!(ok(&[1; MIN_SECRET], 5, 30), Some(Error::Digits));
    assert_eq!(ok(&[1; MIN_SECRET], 9, 30), Some(Error::Digits));
    assert_eq!(ok(&[1; MIN_SECRET], 6, 14), Some(Error::Period));
    assert_eq!(ok(&[1; MIN_SECRET], 6, 121), Some(Error::Period));
    assert_eq!(ok(&[1; MIN_SECRET], MIN_DIGITS, MIN_PERIOD), None);
    assert_eq!(ok(&[1; MAX_SECRET], MAX_DIGITS, MAX_PERIOD), None);
}

#[test]
fn base32_is_read_as_people_write_it() {
    // RFC 4648: "foobar" is MZXW6YTBOI======.
    assert_eq!(&**base32("MZXW6YTBOI======").unwrap(), b"foobar");
    assert_eq!(&**base32("mzxw6ytboi").unwrap(), b"foobar");
    assert_eq!(&**base32("MZXW 6YTB-OI").unwrap(), b"foobar");
    assert_eq!(&**base32("").unwrap(), b"");
    // The secret of the examples of the services.
    assert_eq!(&**base32("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap(), SHA1);
    for bad in ["MZXW6YT1", "MZXW6YT!", "MZXW6YTB\n", "ñ"] {
        assert_eq!(base32(bad).err(), Some(Error::Secret), "{bad:?}");
    }
    assert_eq!(
        base32(&"A".repeat(MAX_BASE32 + 1)).err(),
        Some(Error::Secret)
    );
}

#[test]
fn a_secret_typed_in_base32_makes_the_code_of_the_standard() {
    let totp = Totp::from_base32("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ").unwrap();
    assert_eq!(
        (totp.algorithm, totp.digits, totp.period),
        (Algorithm::Sha1, 6, 30)
    );
    assert_eq!(totp.hotp(0), "755224");
    assert_eq!(
        Totp::from_base32("MZXW6YTB").err(),
        Some(Error::Secret),
        "too short"
    );
}

#[test]
fn nothing_shows_the_secret() {
    let totp = Totp::new(SHA1, Algorithm::Sha1, 6, 30).unwrap();
    let shown = format!("{totp:?}");
    assert!(!shown.contains("1234567890"), "{shown}");
    assert!(shown.contains("hidden"));
    assert_eq!(totp.secret(), SHA1);
}

mod otpauth_tests {
    use super::*;
    use crate::totp::otpauth::{Label, parse};

    const GOOGLE: &str =
        "otpauth://totp/Example:alice@google.com?secret=JBSWY3DPEHPK3PXP&issuer=Example";

    #[test]
    fn an_address_makes_the_code_and_says_who_it_is_for() {
        let (totp, label) = parse(GOOGLE).unwrap();
        assert_eq!(
            (totp.algorithm, totp.digits, totp.period),
            (Algorithm::Sha1, 6, 30)
        );
        assert_eq!(totp.secret(), b"Hello!\xde\xad\xbe\xef");
        assert_eq!(
            label,
            Label {
                issuer: "Example".into(),
                account: "alice@google.com".into()
            }
        );
    }

    #[test]
    fn the_parameters_are_read_and_checked() {
        let (totp, _) = parse("otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&algorithm=sha256&digits=8&period=60").unwrap();
        assert_eq!(
            (totp.algorithm, totp.digits, totp.period),
            (Algorithm::Sha256, 8, 60)
        );
        let secret = "secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let bad = |query: &str| parse(&format!("otpauth://totp/x?{secret}&{query}")).err();
        assert_eq!(bad("algorithm=MD5"), Some(Error::Algorithm));
        assert_eq!(bad("digits=5"), Some(Error::Digits));
        assert_eq!(bad("digits=six"), Some(Error::Digits));
        assert_eq!(bad("period=0"), Some(Error::Period));
        assert_eq!(bad("period=x"), Some(Error::Period));
    }

    #[test]
    fn what_is_encoded_is_decoded_and_what_is_badly_encoded_is_refused() {
        let (_, label) =
            parse("otpauth://totp/My%20Bank%3Aana%40example.org?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(
            label,
            Label {
                issuer: "My Bank".into(),
                account: "ana@example.org".into()
            }
        );
        for bad in ["%", "%4", "%zz", "%ff%fe"] {
            assert_eq!(
                parse(&format!("otpauth://totp/x{bad}?secret=JBSWY3DPEHPK3PXP")).err(),
                Some(Error::Address),
                "{bad}"
            );
        }
    }

    #[test]
    fn the_issuer_of_the_parameter_wins_over_the_one_of_the_label() {
        let (_, label) = parse("otpauth://totp/Old:me?secret=JBSWY3DPEHPK3PXP&issuer=New").unwrap();
        assert_eq!(label.issuer, "New");
        let (_, label) = parse("otpauth://totp/me?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!((label.issuer.as_str(), label.account.as_str()), ("", "me"));
    }

    #[test]
    fn what_is_not_an_address_of_a_code_of_time_is_refused() {
        for bad in [
            "",
            "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1",
            "https://example.org/",
            "otpauth://totp",
            "otpauth://totp/x",
            "otpauth://totp/x?secret=",
            "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&secret=JBSWY3DPEHPK3PXP",
            "otpauth://totp/x?secret=not*base32",
            "otpauth://totp/x?secret=MZXW6YTB",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(
            parse("OTPAUTH://TOTP/x?secret=JBSWY3DPEHPK3PXP").is_ok(),
            "the scheme is not case sensitive"
        );
        let long = format!(
            "otpauth://totp/{}?secret=JBSWY3DPEHPK3PXP",
            "a".repeat(MAX_URI)
        );
        assert_eq!(parse(&long).err(), Some(Error::Address));
    }

    #[test]
    fn text_that_is_drawn_has_no_control_characters_and_is_cut() {
        let (_, label) =
            parse("otpauth://totp/Is%0Asuer:ac%07count?secret=JBSWY3DPEHPK3PXP").unwrap();
        assert!(
            !label.issuer.chars().any(char::is_control)
                && !label.account.chars().any(char::is_control)
        );
        let long = "x".repeat(500);
        let (_, label) = parse(&format!("otpauth://totp/{long}?secret=JBSWY3DPEHPK3PXP")).unwrap();
        assert_eq!(label.account.len(), 128);
    }
}

#[test]
fn base32_gives_the_bytes_it_says() {
    assert_eq!(base32("MFRGGZDF").unwrap().as_slice(), b"abcde");
    assert_eq!(
        base32("GEZDGNBVGY3TQOJQ").unwrap().as_slice(),
        b"1234567890"
    );
    assert_eq!(
        base32("gezd gnbv-gy3t qojq====").unwrap().as_slice(),
        b"1234567890"
    );
}

#[test]
fn the_longest_text_in_base32_is_taken_and_one_more_is_not() {
    assert!(base32(&"A".repeat(MAX_BASE32)).is_ok());
    assert_eq!(
        base32(&"A".repeat(MAX_BASE32 + 1)).unwrap_err(),
        Error::Secret
    );
}

mod more_otpauth {
    use crate::totp::otpauth::parse;

    const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn each_escape_in_a_row_is_read() {
        let (_, label) = parse(&format!("otpauth://totp/%41%42%43?secret={SECRET}")).unwrap();
        assert_eq!(label.account, "ABC");
        let (_, label) = parse(&format!("otpauth://totp/a%40b.com?secret={SECRET}")).unwrap();
        assert_eq!(label.account, "a@b.com");
    }

    #[test]
    fn sha256_is_taken_and_gives_its_codes() {
        let uri = format!("otpauth://totp/x?secret={SECRET}&algorithm=SHA256");
        let (code, _) = parse(&uri).unwrap();
        let sha1 = parse(&format!("otpauth://totp/x?secret={SECRET}"))
            .unwrap()
            .0;
        assert_ne!(code.hotp(1), sha1.hotp(1));
    }
}
