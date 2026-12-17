use crate::totp::{Error, MAX_URI, otpauth::parse};

const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

#[test]
fn an_address_of_the_most_is_taken_and_one_more_is_not() {
    let head = format!("otpauth://totp/{{}}?secret={SECRET}");
    let fill = MAX_URI - (head.len() - 2);
    let exact = head.replace("{}", &"a".repeat(fill));
    assert_eq!(exact.len(), MAX_URI);
    assert!(parse(&exact).is_ok());
    let over = head.replace("{}", &"a".repeat(fill + 1));
    assert_eq!(parse(&over).unwrap_err(), Error::Address);
}

#[test]
fn every_algorithm_is_read() {
    for name in ["SHA1", "sha256", "Sha512"] {
        let uri = format!("otpauth://totp/x?secret={SECRET}&algorithm={name}");
        assert!(parse(&uri).is_ok(), "{name}");
    }
}
