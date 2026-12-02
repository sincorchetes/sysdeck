//! Making tunnels, against the fake NetworkManager.

use super::*;
use crate::{
    fake::{ADDED, ETH0, Fake},
    model::Member,
};

fn member(name: &str, path: &str) -> Member {
    Member {
        name: name.into(),
        path: path.into(),
    }
}

async fn run(fake: &Fake, command: Command) -> Result<Reply, String> {
    NetworkManager::new(fake.bus.connect().await)
        .run(&command)
        .await
}

fn tunnel(tunnel: crate::model::Tunnel, name: &str, local: &str, remote: &str, id: u32) -> Command {
    Command::CreateTunnel(TunnelSpec {
        tunnel,
        name: name.into(),
        parent: None,
        local: local.into(),
        remote: remote.into(),
        id,
    })
}

#[tokio::test]
async fn a_gre_and_an_ipip_tunnel_are_saved_with_their_mode_and_ends_and_brought_up() {
    use crate::model::Tunnel;
    let fake = Fake::start().await;
    let gre = tunnel(Tunnel::Gre, "tun0", "10.0.0.1", "10.0.0.2", 0);
    assert_eq!(run(&fake, gre).await, Ok(Reply::Done));
    run(&fake, tunnel(Tunnel::Ipip, "tun1", "", "10.0.0.3", 0))
        .await
        .unwrap();
    assert_eq!(
        fake.log(),
        [
            "AddConnection ip-tunnel tun0 mode=2 local=10.0.0.1 remote=10.0.0.2 parent=-"
                .to_owned(),
            format!("Activate {ADDED} / /"),
            "AddConnection ip-tunnel tun1 mode=1 local=- remote=10.0.0.3 parent=-".to_owned(),
            format!("Activate {ADDED} / /"),
        ]
    );
}

#[tokio::test]
async fn a_vxlan_is_saved_with_its_id_and_the_interface_it_goes_over() {
    use crate::model::Tunnel;
    let fake = Fake::start().await;
    let command = Command::CreateTunnel(TunnelSpec {
        tunnel: Tunnel::Vxlan,
        name: "vx20".into(),
        parent: Some(member("eth0", ETH0)),
        local: String::new(),
        remote: "239.1.1.1".into(),
        id: 20,
    });
    assert_eq!(run(&fake, command).await, Ok(Reply::Done));
    assert_eq!(
        fake.log()[0],
        "AddConnection vxlan vx20 id=20 local=- remote=239.1.1.1 parent=eth0"
    );
}

#[tokio::test]
async fn a_tunnel_that_does_not_pass_the_checks_sends_nothing() {
    use crate::model::Tunnel;
    let fake = Fake::start().await;
    let outside = Command::CreateTunnel(TunnelSpec {
        tunnel: Tunnel::Vxlan,
        name: "vx20".into(),
        parent: Some(member("eth0", "/org/bluez/hci0")),
        local: String::new(),
        remote: String::new(),
        id: 20,
    });
    let commands = [
        tunnel(Tunnel::Gre, "bad name", "", "10.0.0.2", 0),
        tunnel(Tunnel::Gre, "tun0", "", "", 0),
        tunnel(Tunnel::Gre, "tun0", "", "not an address", 0),
        tunnel(Tunnel::Gre, "tun0", "0.0.0.0", "10.0.0.2", 0),
        tunnel(Tunnel::Gre, "tun0", "", "224.0.0.1", 0),
        tunnel(Tunnel::Ipip, "tun0", "::1", "10.0.0.2", 0),
        tunnel(Tunnel::Vxlan, "vx20", "", "", 0),
        tunnel(Tunnel::Vxlan, "vx20", "", "", 16_777_216),
        outside,
    ];
    for command in commands {
        assert!(run(&fake, command).await.is_err());
    }
    assert!(fake.log().is_empty());
}

#[tokio::test]
async fn a_vxlan_may_join_a_multicast_group_and_a_tunnel_that_fails_to_save_leaves_nothing() {
    use crate::model::Tunnel;
    let fake = Fake::start().await;
    run(&fake, tunnel(Tunnel::Vxlan, "vx30", "", "239.1.1.1", 30))
        .await
        .unwrap();
    let before = fake.log().len();
    assert!(
        run(&fake, tunnel(Tunnel::Gre, "boom", "", "10.0.0.2", 0))
            .await
            .is_err()
    );
    assert_eq!(
        fake.log().len(),
        before,
        "nothing was saved, so nothing is deleted"
    );
}

#[tokio::test]
async fn deleting_a_tunnel_takes_only_its_profile() {
    let fake = Fake::start().await;
    let delete = Command::Delete {
        name: "gre1".into(),
        kind: Kind::Gre,
    };
    assert_eq!(run(&fake, delete).await, Ok(Reply::Done));
    assert_eq!(fake.log(), ["Delete gre1"]);
    let wrong = Command::Delete {
        name: "gre1".into(),
        kind: Kind::Ipip,
    };
    assert!(run(&fake, wrong).await.is_err(), "a GRE is not an IPIP");
}
