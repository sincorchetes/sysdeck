//! The part of a unit name that comes from the name of an application.
//!
//! A systemd unit name is made of ASCII letters, digits and a few signs, and the names of
//! applications are not: `Prueba gráfica`, `Ñandú`, `Café Noir`, `日本語`. So the letters that
//! have a plain form (a Latin letter with an accent or a stroke, a ligature, a full-width
//! letter) are written as that form, Cyrillic and Greek letters are romanized (`scripts`),
//! accents on their own are dropped, and everything else (a script with no table here, such
//! as Chinese, Arabic or Hebrew, a symbol, an emoji) is a separator, like a space. The real
//! name is still the description of the unit, which can hold any text.

mod scripts;

/// The longest part of a unit name that an application name makes.
const MAX_SLUG: usize = 28;

/// Writes `ch`, lowercase, in ASCII, or says it has no plain form.
fn fold(ch: char) -> Option<&'static str> {
    Some(match ch {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'ǎ' | 'ạ'..='ặ' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẹ'..='ệ' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' | 'ỉ' | 'ị' => "i",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' | 'ĸ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' | 'ŋ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'ơ' | 'ǒ' | 'ọ'..='ợ' => {
            "o"
        }
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'ư' | 'ǔ' | 'ụ'..='ự' => {
            "u"
        }
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ỳ'..='ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return scripts::fold(ch),
    })
}

/// Whether `ch` is an accent or another mark that goes on the letter before it (`a` and
/// U+0301 is `á` written in two pieces), which is nothing to write.
fn is_mark(ch: char) -> bool {
    matches!(ch, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}')
}

/// A full-width letter or digit (`Ｆ`, `ｆ`, `１`) as the ASCII one it copies.
fn unwidened(ch: char) -> char {
    match ch {
        '\u{ff10}'..='\u{ff19}' | '\u{ff21}'..='\u{ff3a}' | '\u{ff41}'..='\u{ff5a}' => {
            char::from_u32(u32::from(ch) - 0xfee0).unwrap_or(ch)
        }
        _ => ch,
    }
}

/// Converts an application name or ID into a safe systemd unit name component (`[a-z0-9-]+`, at
/// most 28 characters, never starting or ending with `-`). `app` if nothing of it is left.
pub fn unit_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for ch in name.chars().map(unwidened) {
        if is_mark(ch) {
            continue;
        }
        let mut written = false;
        for lower in ch.to_lowercase() {
            let plain = if lower.is_ascii_alphanumeric() {
                slug.push(lower);
                true
            } else if let Some(folded) = fold(lower) {
                slug.push_str(folded);
                true
            } else {
                false
            };
            written |= plain;
        }
        if written {
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.truncate(MAX_SLUG);
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "app".into()
    } else {
        slug.to_owned()
    }
}

#[cfg(test)]
mod tests;
