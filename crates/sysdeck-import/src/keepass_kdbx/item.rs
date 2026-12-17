//! An item of the vault out of the fields of a KeePass entry: the same for the KDBX file and the
//! XML export, which hold the same entries.

use zeroize::Zeroizing;

use crate::build::Item;

/// The fields a KeePass entry has that the vault has a place for.
const TITLE: &str = "Title";
const USERNAME: &str = "UserName";
const PASSWORD: &str = "Password";
const URL: &str = "URL";
const NOTES: &str = "Notes";
/// Where the one-time code is: an `otpauth://` address (KeePassXC), or just the base32 secret
/// (the plug-in of KeePass 2, and the older KeePassXC).
const OTP_FIELDS: [&str; 3] = ["otp", "TimeOtp-Secret-Base32", "TOTP Seed"];

/// The item of an entry: `field` says the text of a field by its name, and `folder` is the path
/// of its groups.
pub(crate) fn item<'a>(folder: String, field: impl Fn(&str) -> Option<&'a str>) -> Item {
    let text = |name: &str| field(name).unwrap_or_default();
    let secret = |name: &str| Zeroizing::new(text(name).to_owned());
    Item {
        name: text(TITLE).to_owned(),
        username: text(USERNAME).to_owned(),
        url: text(URL).to_owned(),
        folder,
        password: secret(PASSWORD),
        notes: secret(NOTES),
        totp: secret_of_first(&field),
        is_note: false,
    }
}

fn secret_of_first<'a>(field: &impl Fn(&str) -> Option<&'a str>) -> Zeroizing<String> {
    let found = OTP_FIELDS
        .into_iter()
        .filter_map(field)
        .find(|text| !text.trim().is_empty());
    Zeroizing::new(found.unwrap_or_default().to_owned())
}
