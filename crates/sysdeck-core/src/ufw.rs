//! What sysdeck may ask of ufw. The panel, `sysdeck-ufwd` and the program that runs ufw all
//! check against this, so no argument of ufw is ever taken from a caller as it is.

use std::net::IpAddr;

pub mod protocol;

pub const MAX_RULES: usize = 512;
pub const MAX_RULE: usize = 256;

pub const ACTIONS: [&str; 4] = ["allow", "deny", "reject", "limit"];
pub const DIRECTIONS: [&str; 2] = ["in", "out"];
pub const PROTOCOLS: [&str; 3] = ["tcp", "udp", "any"];

/// Which part of a new rule is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Action,
    Direction,
    Port,
    Protocol,
    Source,
}

/// A rule to add: what to do with the traffic to some destination ports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRule {
    action: &'static str,
    direction: &'static str,
    ports: (u16, u16),
    protocol: &'static str,
    source: Option<(IpAddr, u8)>,
}

fn one_of(word: &str, list: &[&'static str]) -> Option<&'static str> {
    list.iter().find(|w| **w == word).copied()
}

fn port(text: &str) -> Option<u16> {
    let plain = text.chars().all(|c| c.is_ascii_digit());
    text.parse().ok().filter(|n| plain && *n > 0)
}

fn source(text: &str) -> Option<Option<(IpAddr, u8)>> {
    if text.is_empty() || text == "any" {
        return Some(None);
    }
    let (address, prefix) = match text.split_once('/') {
        Some((address, prefix)) => (address, Some(prefix)),
        None => (text, None),
    };
    let address: IpAddr = address.parse().ok()?;
    let whole = if address.is_ipv4() { 32 } else { 128 };
    let prefix = match prefix {
        Some(p) => p.parse().ok().filter(|p| *p <= whole)?,
        None => whole,
    };
    Some(Some((address, prefix)))
}

impl NewRule {
    /// `port` is one port or a range (`6000:6010` or `6000-6010`), which needs a protocol.
    /// `from` is an address, a network, or empty for anywhere.
    pub fn parse(
        action: &str,
        direction: &str,
        ports: &str,
        protocol: &str,
        from: &str,
    ) -> Result<Self, Invalid> {
        let action = one_of(action, &ACTIONS).ok_or(Invalid::Action)?;
        let direction = one_of(direction, &DIRECTIONS).ok_or(Invalid::Direction)?;
        let protocol = one_of(protocol, &PROTOCOLS).ok_or(Invalid::Protocol)?;
        let (first, last) = ports.split_once([':', '-']).unwrap_or((ports, ports));
        let ports = port(first)
            .zip(port(last))
            .filter(|(a, b)| a <= b)
            .ok_or(Invalid::Port)?;
        if ports.0 != ports.1 && protocol == "any" {
            return Err(Invalid::Protocol);
        }
        let source = source(from).ok_or(Invalid::Source)?;
        Ok(Self {
            action,
            direction,
            ports,
            protocol,
            source,
        })
    }

    /// The five words [`NewRule::parse`] takes, written the one way.
    pub fn words(&self) -> [String; 5] {
        let from = match self.source {
            Some((address, prefix)) => format!("{address}/{prefix}"),
            None => "any".to_owned(),
        };
        [
            self.action.to_owned(),
            self.direction.to_owned(),
            self.port_text(),
            self.protocol.to_owned(),
            from,
        ]
    }

    fn port_text(&self) -> String {
        match self.ports {
            (first, last) if first == last => first.to_string(),
            (first, last) => format!("{first}:{last}"),
        }
    }

    /// The arguments of ufw that add the rule.
    pub fn args(&self) -> Vec<String> {
        let [action, direction, port, protocol, from] = self.words();
        let mut args = vec![action, direction];
        if protocol != "any" {
            args.extend(["proto".to_owned(), protocol]);
        }
        args.extend(["from".to_owned(), from]);
        args.extend(["to", "any", "port"].map(str::to_owned));
        args.push(port);
        args
    }

    /// Whether the rule keeps SSH from getting in.
    pub fn shuts_ssh_out(&self) -> bool {
        matches!(self.action, "deny" | "reject")
            && self.direction == "in"
            && self.protocol != "udp"
            && (self.ports.0..=self.ports.1).contains(&22)
    }
}

/// The rules in what `ufw show added` prints: one `ufw ...` line each.
pub fn parse_added(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("ufw "))
        .filter(|rule| rule.len() <= MAX_RULE && !rule.chars().any(char::is_control))
        .take(MAX_RULES)
        .map(str::to_owned)
        .collect()
}

/// The words of a listed rule, without its comment. Quotes hold a name with spaces.
fn words_of(rule: &str) -> Option<Vec<String>> {
    let rule = rule.split(" comment '").next()?;
    let (mut words, mut word, mut quoted) = (Vec::new(), String::new(), false);
    for c in rule.chars() {
        match c {
            '\'' => quoted = !quoted,
            ' ' if !quoted => {
                words.extend(Some(std::mem::take(&mut word)).filter(|w| !w.is_empty()))
            }
            c => word.push(c),
        }
    }
    words.extend(Some(word).filter(|w| !w.is_empty()));
    (!quoted).then_some(words)
}

/// The arguments of ufw that delete a listed rule. By what it says, not by its number, which
/// another change could have moved. `None` if the line is not a rule ufw would list.
pub fn delete_args(rule: &str) -> Option<Vec<String>> {
    let mut words = words_of(rule)?;
    // A forwarding rule is deleted with `ufw route delete ...`.
    let at = usize::from(words.first().is_some_and(|w| w == "route"));
    let known = words.get(at).is_some_and(|w| ACTIONS.contains(&w.as_str()));
    if !known || words.iter().any(|w| w.starts_with('-')) {
        return None;
    }
    words.insert(at, "delete".to_owned());
    Some(words)
}

/// Whether a listed rule is one that lets SSH in, so deleting it may cut a session off.
pub fn lets_ssh_in(rule: &str) -> bool {
    let words = words_of(rule).unwrap_or_default();
    matches!(words.first().map(String::as_str), Some("allow" | "limit"))
        && words
            .iter()
            .any(|w| ["22", "22/tcp", "ssh", "OpenSSH", "SSH"].contains(&w.as_str()))
}

#[cfg(test)]
mod tests;
