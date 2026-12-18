//! Sizes with libvirt's units (`<memory unit='KiB'>`, KiB when no unit is given).

use crate::error::XmlError;
use crate::tree::Node;

/// The bytes of a `<memory>`-like element; consumes its `unit`.
pub fn bytes_of(node: &mut Node) -> Result<u64, XmlError> {
    let factor: u64 = match node.take_attr("unit").as_deref().unwrap_or("KiB") {
        "b" | "bytes" => 1,
        "KB" => 1_000,
        "k" | "KiB" => 1 << 10,
        "MB" => 1_000_000,
        "M" | "MiB" => 1 << 20,
        "GB" => 1_000_000_000,
        "G" | "GiB" => 1 << 30,
        "TB" => 1_000_000_000_000,
        "T" | "TiB" => 1 << 40,
        _ => return Err(XmlError::Invalid("memory unit")),
    };
    let count: u64 = node
        .content()
        .parse()
        .map_err(|_| XmlError::Invalid("memory size"))?;
    count
        .checked_mul(factor)
        .ok_or(XmlError::Invalid("memory size"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(attrs: &[(&str, &str)], text: &str) -> Node {
        Node {
            name: "memory".into(),
            attrs: attrs
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            children: Vec::new(),
            text: text.into(),
            taken: false,
        }
    }

    #[test]
    fn every_unit_has_its_factor() {
        let cases = [
            ("b", 1),
            ("bytes", 1),
            ("KB", 1_000),
            ("k", 1_024),
            ("KiB", 1_024),
            ("MB", 1_000_000),
            ("M", 1_048_576),
            ("MiB", 1_048_576),
            ("GB", 1_000_000_000),
            ("G", 1 << 30),
            ("GiB", 1 << 30),
            ("TB", 1_000_000_000_000),
            ("T", 1 << 40),
            ("TiB", 1 << 40),
        ];
        for (unit, factor) in cases {
            assert_eq!(
                bytes_of(&mut node(&[("unit", unit)], "3")),
                Ok(3 * factor),
                "{unit}"
            );
        }
    }

    #[test]
    fn no_unit_means_kib_and_the_unit_is_consumed() {
        let mut n = node(&[], " 8 ");
        assert_eq!(bytes_of(&mut n), Ok(8192));
        let mut with_unit = node(&[("unit", "MiB")], "1");
        assert_eq!(bytes_of(&mut with_unit), Ok(1 << 20));
        assert!(with_unit.attrs.is_empty());
    }

    #[test]
    fn bad_units_sizes_and_overflow_are_errors() {
        assert!(bytes_of(&mut node(&[("unit", "furlong")], "1")).is_err());
        assert!(bytes_of(&mut node(&[], "-1")).is_err());
        assert!(bytes_of(&mut node(&[], "x")).is_err());
        assert!(bytes_of(&mut node(&[("unit", "TiB")], "18446744073709551615")).is_err());
    }
}
