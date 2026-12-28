//! The IP settings of one interface of netplan's YAML. Keys sysdeck does not manage are left
//! as they are.

use serde_json::{Map, Value, json};
use sysdeck_core::netconf::{
    Cidr, Family, IpConfig, IpSettings, MAX_ADDRESSES, MAX_DNS, MAX_ROUTES, Method, Route,
    parse_cidr, parse_ip,
};

pub type Node = Map<String, Value>;

/// netplan takes `yes`, `on` and `true` alike.
pub fn truth(value: Option<&Value>) -> Option<bool> {
    match value? {
        Value::Bool(on) => Some(*on),
        Value::String(word) => match word.to_ascii_lowercase().as_str() {
            "yes" | "true" | "on" | "y" => Some(true),
            "no" | "false" | "off" | "n" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn texts(value: Option<&Value>) -> impl Iterator<Item = &str> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn routes_of(node: &Node) -> impl Iterator<Item = &Value> {
    node.get("routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// A route with only what the form holds; others (tables, scopes...) are not ours to rewrite.
fn simple(route: &Value) -> Option<(&str, &str, Option<u32>)> {
    let map = route.as_object()?;
    let known = map
        .keys()
        .all(|k| matches!(k.as_str(), "to" | "via" | "metric"));
    let metric = map
        .get("metric")
        .and_then(Value::as_u64)
        .and_then(|m| u32::try_from(m).ok());
    known.then_some((map.get("to")?.as_str()?, map.get("via")?.as_str()?, metric))
}

fn is_default<A: Family>(to: &str) -> bool {
    to == "default" || parse_cidr::<A>(to).is_ok_and(|c| c.prefix == 0)
}

fn read_family<A: Family>(node: &Node, dhcp: &str, gateway_key: &str) -> IpSettings<A> {
    let addresses: Vec<Cidr<A>> = texts(node.get("addresses"))
        .filter_map(|a| parse_cidr(a).ok())
        .take(MAX_ADDRESSES)
        .collect();
    let mut gateway = node
        .get(gateway_key)
        .and_then(Value::as_str)
        .and_then(|g| parse_ip(g).ok());
    let mut routes = Vec::new();
    for (to, via, metric) in routes_of(node).filter_map(simple) {
        let Ok(next_hop) = parse_ip::<A>(via) else {
            continue;
        };
        if is_default::<A>(to) {
            gateway = Some(next_hop);
        } else if let Ok(destination) = parse_cidr::<A>(to)
            && routes.len() < MAX_ROUTES
        {
            routes.push(Route {
                destination,
                next_hop,
                metric,
            });
        }
    }
    let dns = texts(node.get("nameservers").and_then(|n| n.get("addresses")))
        .filter_map(|a| parse_ip(a).ok())
        .take(MAX_DNS)
        .collect();
    let overrides = node.get(&format!("{dhcp}-overrides"));
    let off = |key: &str| truth(overrides.and_then(|o| o.get(key))) == Some(false);
    let method = if truth(node.get(dhcp)) == Some(true) {
        Method::Auto
    } else if addresses.is_empty() {
        Method::Disabled
    } else {
        Method::Manual
    };
    IpSettings {
        method,
        addresses,
        gateway,
        dns,
        routes,
        ignore_auto_dns: off("use-dns"),
        never_default: off("use-routes"),
    }
}

pub fn read(node: &Node) -> IpConfig {
    IpConfig {
        v4: read_family(node, "dhcp4", "gateway4"),
        v6: read_family(node, "dhcp6", "gateway6"),
    }
}

/// Whether the YAML says something about addresses that writing would lose.
pub fn writable(node: &Node) -> bool {
    node.get("addresses")
        .and_then(Value::as_array)
        .is_none_or(|list| list.iter().all(Value::is_string))
}

fn route<A: Family>(to: String, via: A, metric: Option<u32>) -> Value {
    let mut map = Node::new();
    map.insert("to".into(), Value::String(to));
    map.insert("via".into(), Value::String(via.to_string()));
    if let Some(metric) = metric {
        map.insert("metric".into(), metric.into());
    }
    Value::Object(map)
}

fn routes_for<A: Family>(settings: &IpSettings<A>) -> impl Iterator<Item = Value> {
    let default = settings
        .gateway
        .map(|via| route("default".into(), via, None));
    // `default` alone does not say which family it is for.
    let default = default.map(|mut r| {
        let all = if A::BITS == 32 { "0.0.0.0/0" } else { "::/0" };
        // A route is a mapping; one that is not is left as it is.
        if let Some(route) = r.as_object_mut() {
            route.insert("to".into(), Value::String(all.into()));
        }
        r
    });
    let others = settings
        .routes
        .iter()
        .map(|r| route(r.destination.to_string(), r.next_hop, r.metric));
    default.into_iter().chain(others)
}

fn set_overrides<A: Family>(node: &mut Node, dhcp: &str, settings: &IpSettings<A>) {
    let key = format!("{dhcp}-overrides");
    let mut overrides = node
        .remove(&key)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    for (name, off) in [
        ("use-dns", settings.ignore_auto_dns),
        ("use-routes", settings.never_default),
    ] {
        if off {
            overrides.insert(name.into(), Value::Bool(false));
        } else {
            overrides.remove(name);
        }
    }
    if !overrides.is_empty() {
        node.insert(key, Value::Object(overrides));
    }
}

fn put_list(node: &mut Node, key: &str, list: Vec<Value>) {
    if list.is_empty() {
        node.remove(key);
    } else {
        node.insert(key.into(), Value::Array(list));
    }
}

fn strings(list: impl Iterator<Item = String>) -> Vec<Value> {
    list.map(Value::String).collect()
}

/// Writes both families at once, since netplan keeps their addresses and routes together.
pub fn write(node: &mut Node, config: &IpConfig) {
    let IpConfig { v4, v6 } = config;
    let manual = |method| method == Method::Manual;
    let addresses4 = v4.addresses.iter().filter(|_| manual(v4.method));
    let addresses6 = v6.addresses.iter().filter(|_| manual(v6.method));
    let addresses = addresses4
        .map(ToString::to_string)
        .chain(addresses6.map(ToString::to_string));
    put_list(node, "addresses", strings(addresses));
    node.insert("dhcp4".into(), json!(v4.method == Method::Auto));
    let dhcp6 = matches!(v6.method, Method::Auto | Method::Dhcp);
    node.insert("dhcp6".into(), json!(dhcp6));
    if matches!(v6.method, Method::Disabled | Method::LinkLocal) {
        node.insert("accept-ra".into(), json!(false));
    } else {
        node.remove("accept-ra");
    }
    node.remove("gateway4");
    node.remove("gateway6");
    let kept = routes_of(node)
        .filter(|r| simple(r).is_none())
        .cloned()
        .collect::<Vec<_>>();
    let routes = routes_for(v4).chain(routes_for(v6)).chain(kept);
    let routes = routes.collect();
    put_list(node, "routes", routes);
    let dns = v4
        .dns
        .iter()
        .map(ToString::to_string)
        .chain(v6.dns.iter().map(ToString::to_string));
    let dns = strings(dns);
    let mut servers = node
        .remove("nameservers")
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    put_list(&mut servers, "addresses", dns);
    if !servers.is_empty() {
        node.insert("nameservers".into(), Value::Object(servers));
    }
    set_overrides(node, "dhcp4", v4);
    set_overrides(node, "dhcp6", v6);
}
