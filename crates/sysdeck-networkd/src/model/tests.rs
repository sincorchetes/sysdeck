use super::*;

pub const JSON: &str = r#"{"Interfaces":[
 {"Index":1,"Name":"lo","Type":"loopback"},
 {"Index":2,"Name":"ens3","Type":"ether","OperationalState":"routable",
  "AdministrativeState":"configured","NetworkFile":"/run/systemd/network/10-netplan-ens3.network",
  "Addresses":[{"Family":2,"Address":[10,0,0,5],"PrefixLength":24},
               {"Family":2,"Address":[10,0,0],"PrefixLength":24},
               {"Family":10,"Address":[254,128,0,0,0,0,0,0,0,0,0,0,0,0,0,1],"PrefixLength":64}],
  "Routes":[{"DestinationPrefixLength":0,"Gateway":[10,0,0,1]},
            {"DestinationPrefixLength":24,"Gateway":[10,0,0,9]},
            {"DestinationPrefixLength":0,"Gateway":[10,0,0,1]}],
  "DNS":[{"Family":2,"Address":[1,1,1,1]}]},
 {"Name":"no index"}
]}"#;

#[test]
fn interfaces_are_read_with_their_addresses_default_gateways_and_dns() {
    let found = links(JSON).unwrap();
    assert_eq!(found.len(), 1);
    let link = &found[0];
    assert_eq!((link.index, link.name.as_str()), (2, "ens3"));
    assert_eq!(link.addresses, ["10.0.0.5/24", "fe80::1/64"]);
    assert_eq!(link.gateways, ["10.0.0.1"]);
    assert_eq!(link.dns, ["1.1.1.1"]);
    assert!(link.written_by_netplan());
    assert_eq!(link.operational, "routable");
}

#[test]
fn what_is_not_understood_is_an_error_or_left_out_never_a_panic() {
    for odd in ["", "[]", "{}", r#"{"Interfaces":3}"#, "{\"Interfaces\""] {
        assert_eq!(links(odd), None, "{odd:?}");
    }
    let odd = r#"{"Interfaces":[{"Index":9999999999,"Name":"x"},{"Index":1,"Name":7},
                 {"Index":3,"Name":"a\u001b","Addresses":"no","DNS":[{"Address":[999]}]}]}"#;
    let found = links(odd).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "a");
    assert!(found[0].dns.is_empty() && !found[0].written_by_netplan());
}
