{ pkgs ? import <nixpkgs> { } }:

# `sysdeck-libvirt-rpc` against a real libvirtd (step 10 of docs/design/machines.md): what the fake
# daemon of the unit tests cannot say. It runs the client of the probe (`sysdeck-libvirt-rpc-probe`)
# as root and as normal users on `/run/libvirt/libvirt-sock`, where libvirtd takes the identity from
# the peer of the socket and asks polkit for each call:
#   - the handshake, the list, the XML, the counters and the seven actions, in their real numbers;
#   - every polkit action of the table of the client exists in the installed policy, and every change
#     is stricter than "yes" by default;
#   - a user with no right to manage is refused at the connection, a user who may manage but not
#     start is refused at the action (and nothing changes), and when polkit allows it, it happens.
#   nix-build nix/tests/libvirt-rpc.nix
let
  probe = pkgs.callPackage ../package.nix { crates = [ "sysdeck-libvirt-rpc" ]; };
  uuid = "11111111-2222-3333-4444-555555555555";
  common = { lib, ... }: {
    virtualisation.libvirtd = {
      enable = true;
      # What the design asks (machines.md, decision 13): libvirtd judges each call by polkit, for the
      # user at the other end of the socket.
      extraConfig = ''
        access_drivers = [ "polkit" ]
      '';
    };
    # The socket is open to everybody; libvirtd (auth_unix_rw = "polkit" in the module) then asks
    # polkit about `org.libvirt.unix.manage` for the connection and about each call.
    systemd.sockets.libvirtd.socketConfig.SocketMode = lib.mkForce "0666";
    users.users.alice = { isNormalUser = true; uid = 1000; };
    users.users.bob = { isNormalUser = true; uid = 1001; };
    environment.systemPackages = [ probe pkgs.polkit ];
    environment.etc."probe.xml".text = ''
      <domain type='qemu'>
        <name>probe</name>
        <uuid>${uuid}</uuid>
        <memory unit='KiB'>65536</memory>
        <vcpu>1</vcpu>
        <os><type arch='x86_64' machine='pc'>hvm</type><bios useserial='yes'/></os>
        <devices>
          <serial type='pty'><target port='0'/></serial>
          <console type='pty'><target type='serial' port='0'/></console>
        </devices>
      </domain>
    '';
    virtualisation.memorySize = 2048;
  };
  rule = ids: ''
    polkit.addRule(function(action, subject) {
      if (subject.user == "alice" && (${builtins.concatStringsSep " || " (map (id: ''action.id == "${id}"'') ids)})) {
        return polkit.Result.YES;
      }
    });
  '';
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-libvirt-rpc";

  # alice may manage and read; bob may do nothing.
  nodes.deny = { ... }: {
    imports = [ common ];
    security.polkit.extraConfig = rule [ "org.libvirt.unix.manage" ];
  };
  # alice may also start and stop.
  nodes.allow = { ... }: {
    imports = [ common ];
    security.polkit.extraConfig = rule [
      "org.libvirt.unix.manage"
      "org.libvirt.api.domain.start"
      "org.libvirt.api.domain.stop"
      "org.libvirt.api.domain.open-device"
    ];
  };

  testScript = ''
    import shlex
    PROBE = "sysdeck-libvirt-rpc-probe"
    UUID = "${uuid}"
    as_user = lambda user, cmd: f"su {user} -s /bin/sh -c " + shlex.quote(cmd + " 2>&1")
    failures = []

    def attempt(name, body):
        try:
            body()
            print(f"PASS {name}")
        except Exception as error:
            print(f"FAIL {name}: {str(error)[:900]}")
            failures.append(name)

    def probe(node, user, args):
        status, out = node.execute(as_user(user, f"{PROBE} {args}"))
        print(f"--- {user}: {PROBE} {args} -> {status}\n{out}")
        assert status == 0 and "FAIL" not in out, out
        return out

    start_all()
    for node in (deny, allow):
        node.wait_for_unit("multi-user.target")
        node.wait_for_unit("libvirtd.socket")
        node.succeed("virsh define /etc/probe.xml")

    # The ids of the table of the client exist in the policy that is installed, and no change is
    # allowed by default to anybody who is not authorized.
    def policy():
        listed = probe(deny, "alice", "actions").split("\n")
        rows = [line.split() for line in listed if line.strip()]
        assert len(rows) >= 10, rows
        for group, action in rows:
            out = deny.succeed(f"pkaction --verbose --action-id {action}")
            if group == "write":
                for line in out.split("\n"):
                    if "implicit" in line:
                        assert line.split(":")[1].strip() != "yes", f"{action}: {line}"
    attempt("polkit: every id of the table exists, no change is yes by default", policy)

    attempt("root: connects", lambda: probe(deny, "root", "connect ok"))
    attempt("root: the reads", lambda: probe(deny, "root", f"read {UUID}"))
    attempt("root: the seven actions", lambda: probe(deny, "root", f"lifecycle {UUID}"))

    attempt("alice (may manage): connects", lambda: probe(deny, "alice", "connect ok"))
    attempt("alice: reads", lambda: probe(deny, "alice", f"read {UUID}"))
    def refused():
        probe(deny, "alice", f"act {UUID} start denied")
        assert "shut off" in deny.succeed("virsh domstate probe"), "the machine changed"
    attempt("alice: start is refused by polkit and nothing changes", refused)
    attempt("bob (may not manage): is refused at the connection", lambda: probe(deny, "bob", "connect denied"))

    def allowed():
        probe(allow, "alice", f"act {UUID} start ok")
        assert "running" in allow.succeed("virsh domstate probe"), "it did not start"
        probe(allow, "alice", f"act {UUID} forceoff ok")
        assert "shut off" in allow.succeed("virsh domstate probe"), "it did not stop"
    attempt("alice: start and force off when polkit allows them", allowed)

    # The serial console. The machine runs with `<bios useserial='yes'/>`, so its BIOS prints a
    # banner on the console when it starts; the probe opens the console, says READY, and the test
    # resets the machine so that the guest prints while the console is open.
    def console(node, user, tag):
        node.succeed("virsh start probe")
        log = f"/tmp/console-{tag}.log"
        node.succeed(f"({as_user(user, PROBE + ' console ' + UUID + ' ok')} > {log} &)")
        node.wait_until_succeeds(f"grep -q READY {log}", timeout=30)
        node.succeed("virsh reset probe")
        node.wait_until_succeeds(f"grep -q 'PASS console: typing' {log}", timeout=90)
        out = node.succeed(f"cat {log}")
        print(out)
        assert "FAIL" not in out and "the guest prints" in out, out
        node.succeed("virsh destroy probe")

    attempt("console: root opens it and the guest prints on it", lambda: console(deny, "root", "root"))

    def console_refused():
        deny.succeed("virsh start probe")
        probe(deny, "alice", f"console {UUID} denied")
        deny.succeed("virsh destroy probe")
    attempt("console: refused by polkit to a user who may not open devices", console_refused)

    attempt("console: opens for a user whom polkit allows", lambda: console(allow, "alice", "alice"))

    assert not failures, "FAILED: " + ", ".join(failures)
  '';
}
