//! IP settings as the words that cross D-Bus: seven per family, checked on the way in with
//! the same rules the NetworkManager panels use.

use crate::netconf::{
    Family, IpConfig, IpSettings, Method, format_addresses, format_ips, format_routes,
    parse_addresses, parse_ip, parse_ips, parse_routes, validate,
};

const PER_FAMILY: usize = 7;

fn flag(on: bool) -> String {
    u8::from(on).to_string()
}

fn encode<A: Family>(settings: &IpSettings<A>) -> [String; PER_FAMILY] {
    [
        settings.method.name().to_owned(),
        format_addresses(&settings.addresses),
        settings.gateway.map(|g| g.to_string()).unwrap_or_default(),
        format_ips(&settings.dns),
        format_routes(&settings.routes),
        flag(settings.ignore_auto_dns),
        flag(settings.never_default),
    ]
}

fn decode<A: Family>(words: &[String]) -> Option<IpSettings<A>> {
    let [method, addresses, gateway, dns, routes, ignore, never] = words else {
        return None;
    };
    let on = |word: &str| match word {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    };
    let gateway = match gateway.as_str() {
        "" => None,
        text => Some(parse_ip(text).ok()?),
    };
    let settings = IpSettings {
        method: Method::from_name(method)?,
        addresses: parse_addresses(addresses).ok()?,
        gateway,
        dns: parse_ips(dns).ok()?,
        routes: parse_routes(routes).ok()?,
        ignore_auto_dns: on(ignore)?,
        never_default: on(never)?,
    };
    validate(&settings).ok()?;
    Some(settings)
}

pub fn encode_ip(config: &IpConfig) -> Vec<String> {
    encode(&config.v4)
        .into_iter()
        .chain(encode(&config.v6))
        .collect()
}

pub fn decode_ip(words: &[String]) -> Option<IpConfig> {
    if words.len() != 2 * PER_FAMILY {
        return None;
    }
    let (v4, v6) = words.split_at(PER_FAMILY);
    Some(IpConfig {
        v4: decode(v4)?,
        v6: decode(v6)?,
    })
}
