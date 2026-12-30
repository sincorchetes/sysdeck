{ pkgs
  # Where the programs are: a folder with `sysdeck-keyringd`, shared with the virtual machine.
  # Built in the shell of the repository with `cargo build --release -p sysdeck-keyringd -p sysdeck-owners
  # -p sysdeck-keyring-login` and `cargo build --release -p sysdeck-keyringd --example door-call` (the owner
  # of these tests, installed as `/opt/owner/sysdeck`), and copied there.
  # The folder is outside the store, so the test is run with its `driver` (not `nix build` of
  # the test), outside the sandbox:
  #   nix build --impure -o /tmp/keyring-nm-driver --expr \
  #     '(import ./nix/tests/keyring-nm.nix { pkgs = import <nixpkgs> { }; }).driver'
  #   /tmp/keyring-nm-driver/bin/nixos-test-driver
, binDir ? "/home/sincorchetes/Projects/sysdeck-vmbin"
}:

# The agent of NetworkManager in the keyring, against the real NetworkManager: it registers, it
# keeps what NetworkManager hands over when a connection is added with a password that an agent
# owns, it gives it back when the connection is brought up, and it forgets it when the connection
# goes. A wired 802.1X connection is the one that asks for a secret without any hardware.
let
  bin = "/opt/sysdeck";
  probes = import ./keyring-probes.nix { inherit pkgs bin; };
  files = pkgs.runCommand "sysdeck-keyring-files" { } ''
    mkdir -p $out/lib/systemd/user $out/share/dbus-1/services
    ${probes.install}
    sed 's|@BINDIR@|${bin}|g' ${../../packaging/user/sysdeck-keyringd.service.in} \
      > $out/lib/systemd/user/sysdeck-keyringd.service
    sed 's|@BINDIR@|${bin}|g' ${../../packaging/user/org.sysdeck.Keyring1.service.in} \
      > $out/share/dbus-1/services/org.sysdeck.Keyring1.service
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-keyring-nm";

  nodes.machine = { config, lib, pkgs, ... }: {
    users.users.alice = {
      isNormalUser = true;
      uid = 1000;
      password = "secret-of-alice";
      extraGroups = [ "networkmanager" ];
    };
    networking.networkmanager = {
      enable = true;
      logLevel = "DEBUG";
    };
    networking.useDHCP = lib.mkForce false;
    # A second card for NetworkManager to put a wired connection on.
    virtualisation.vlans = [ 1 ];
    systemd.packages = [ files ];
    systemd.user.sockets = probes.sockets;
    systemd.services.sysdeck-bin = probes.copy;
    services.dbus.packages = [ files ];
    security.polkit.enable = true;
    systemd.services.session = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" ];
      environment.XDG_SESSION_TYPE = "wayland";
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
      };
    };
    environment.systemPackages = [ pkgs.systemd ];
    virtualisation.sharedDirectories.bin = { source = binDir; target = "/mnt/bin"; };
  };

  testScript = ''
    ENV = "XDG_RUNTIME_DIR=/run/user/1000"
    CALL = "/opt/owner/sysdeck --user call org.sysdeck.Keyring1 /org/sysdeck/Keyring1 org.sysdeck.Keyring1"
    SH = "/run/current-system/sw/bin/bash"
    UUID = "0f7c4d2e-1111-4222-8333-444455556666"
    PASSWORD = "wired-secret-of-bob"

    def alice(command):
        return machine.succeed(f'su alice -s {SH} -c "{ENV} {command}"')

    def alice_status(command):
        return machine.execute(f'su alice -s {SH} -c "{ENV} {command} 2>&1"')

    def status():
        return alice(f"{CALL} Status").strip()

    def listing():
        return alice(f"{CALL} List")

    machine.wait_for_unit("multi-user.target")
    # Only the programs of sysdeck may call the keyring, told by their name and by being root's.
    machine.succeed("mkdir -p /opt/owner && chmod 755 /opt/owner && install -m755 /mnt/bin/door-call /opt/owner/sysdeck")
    machine.wait_for_unit("NetworkManager.service")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")

    # The keyring is started by the bus, and tells NetworkManager about its agent.
    assert status() == "bb false false", status()
    machine.wait_until_succeeds("journalctl -u NetworkManager --no-pager | grep -q org.sysdeck.keyring", timeout=60)
    alice(f"{CALL} Create h 3 3< <(printf %s 'hunter2-of-alice')")
    assert status() == "bb true true", status()

    # A connection whose password an agent owns: NetworkManager hands the password to the
    # agents to keep, and does not write it in its file.
    alice(
        f"nmcli connection add type ethernet ifname eth1 con-name dot1x connection.uuid {UUID} "
        "802-1x.eap peap 802-1x.identity bob 802-1x.phase2-auth mschapv2 "
        f"802-1x.password {PASSWORD} 802-1x.password-flags 1 ipv4.method disabled ipv6.method disabled"
    )
    machine.wait_until_succeeds(
        f"su alice -s {SH} -c \"{ENV} {CALL} List\" | grep -q '802-1x'", timeout=30
    )
    kept = listing()
    assert "dot1x (802-1x)" in kept and UUID in kept, kept
    assert PASSWORD not in kept
    machine.fail(f"grep -rq {PASSWORD} /etc/NetworkManager/system-connections/")

    # Bringing it up: NetworkManager needs the password and asks the agents. (It will not get
    # as far as authenticating: there is nobody to authenticate to.)
    code, out = alice_status("nmcli connection up dot1x ifname eth1")
    machine.wait_until_succeeds("journalctl _UID=1000 --no-pager | grep -q 'asks for 802-1x of " + UUID + "'", timeout=30)
    assert "Secrets were required, but not provided" not in out, out

    # Locked, with nobody to ask: no secrets, and it says so. The agent does not make the
    # window appear on a machine that has none.
    alice(f"{CALL} Lock")
    code, out = alice_status("nmcli connection up dot1x ifname eth1")
    assert "Secrets were required" in out, out
    assert status() == "bb true false", status()

    # The connection goes, and so do its secrets.
    alice(f"{CALL} Unlock h 3 3< <(printf %s 'hunter2-of-alice')")
    alice("nmcli connection delete dot1x")
    machine.wait_until_succeeds(
        f"su alice -s {SH} -c \"{ENV} {CALL} List\" | grep -vq '802-1x'", timeout=30
    )

    # A Wi-Fi password as the panel hands it over (the flag 1 that `sysdeck-wifi` sets when the
    # keyring is open): kept by the agent, and not in the file of the connection.
    alice(
        "nmcli connection add type wifi con-name cafe ifname '*' ssid cafe "
        "wifi-sec.key-mgmt wpa-psk wifi-sec.psk correct-horse-battery wifi-sec.psk-flags 1"
    )
    machine.wait_until_succeeds(
        f"su alice -s {SH} -c \"{ENV} {CALL} List\" | grep -q 'cafe (802-11-wireless-security)'", timeout=30
    )
    machine.fail("grep -rq correct-horse-battery /etc/NetworkManager/system-connections/")
    alice("nmcli connection delete cafe")

    # The password was never written where it should not be.
    journal = machine.succeed("journalctl --no-pager")
    assert PASSWORD not in journal and "hunter2-of-alice" not in journal
    assert "correct-horse-battery" not in journal
  '';
}
