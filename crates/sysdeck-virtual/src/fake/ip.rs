//! The IP configuration of the bridge, as the fake NetworkManager gives it.

use std::collections::HashMap;

use zbus::{OwnedVariant, Variant, interface};

type Dicts = Vec<HashMap<String, OwnedVariant>>;

fn owned<'a, T>(value: T) -> OwnedVariant
where
    Variant<'a>: From<T>,
{
    Variant::from(value).try_to_owned().expect("an owned value")
}

fn dict(pairs: Vec<(&str, OwnedVariant)>) -> HashMap<String, OwnedVariant> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

pub struct Ip4Config;

#[interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip4Config {
    #[zbus(property)]
    fn address_data(&self) -> Dicts {
        vec![dict(vec![
            ("address", owned("192.168.5.2")),
            ("prefix", owned(24_u32)),
        ])]
    }

    #[zbus(property)]
    fn gateway(&self) -> String {
        "192.168.5.1".into()
    }

    #[zbus(property)]
    fn nameserver_data(&self) -> Dicts {
        vec![dict(vec![("address", owned("1.1.1.1"))])]
    }
}
