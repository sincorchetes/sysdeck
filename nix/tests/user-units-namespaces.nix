{ pkgs ? import <nixpkgs> { } }:

# The Finder pass, a user unit, run for real with the file system and the kernel closed
# (`ProtectSystem=strict`, `ProtectHome=read-only`, `StateDirectory=`, `PrivateNetwork=`...): it must
# still read the home and write its index, in the only folder that stays writable. And the closing is
# real on this machine: a transient unit with the same lines cannot write in the home. The other unit
# that took the same lines, `sysdeck-wm-sessiond`, is tried alive in `wm-session.nix`.
#   nix-build nix/tests/user-units-namespaces.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-user-units-namespaces";

  nodes.machine = { pkgs, ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck = {
      enable = true;
      finder.enable = true;
    };
    users.users.alice = { isNormalUser = true; uid = 1000; };
    # A session of logind for alice, as a login would make it (the user manager and the session bus).
    systemd.services.session = {
      wantedBy = [ "multi-user.target" ];
      after = [ "systemd-user-sessions.service" ];
      serviceConfig = {
        User = "alice";
        PAMName = "login";
        ExecStart = "${pkgs.coreutils}/bin/sleep infinity";
      };
    };
    virtualisation.memorySize = 2048;
  };

  testScript = ''
    import shlex
    ENV = "XDG_RUNTIME_DIR=/run/user/1000"
    alice = lambda cmd: machine.succeed("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"{ENV} {cmd}"))
    alice_status = lambda cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote(f"{ENV} {cmd} 2>&1"))
    unit = "sysdeck-finder-scan.service"
    state = "/home/alice/.local/state/sysdeck/finder"

    machine.wait_for_unit("multi-user.target")
    machine.wait_until_succeeds("loginctl list-sessions | grep -q alice", timeout=60)
    machine.wait_for_unit("user@1000.service")

    text = alice(f"systemctl --user cat {unit}")
    for line in ("ProtectSystem=strict", "ProtectHome=read-only", "StateDirectory=sysdeck/finder", "PrivateNetwork=true", "PrivateDevices=true"):
        assert line in text, (line, text)
    assert "@BINDIR@" not in text, text

    # The closing is real here: the same lines on a transient unit refuse a write in the home.
    status, out = alice_status(
        "systemd-run --user --wait --collect -P -p ProtectSystem=strict -p ProtectHome=read-only "
        "-p PrivateTmp=true /run/current-system/sw/bin/touch /home/alice/blocked"
    )
    print(out)
    assert status != 0, "a transient unit with ProtectHome=read-only wrote in the home: the options are not applied"
    machine.fail("test -e /home/alice/blocked")

    # The pass reads the home and writes its index where it is allowed.
    alice("mkdir -p /home/alice/docs && echo hi > /home/alice/docs/note.txt")
    alice(f"systemctl --user start {unit}")
    print(alice(f"systemctl --user show -p Result -p ExecMainStatus {unit}"))
    assert alice(f"systemctl --user show -p Result --value {unit}").strip() == "success"
    listing = alice(f"ls -A {state}").strip()
    assert listing, f"the pass left nothing in {state}"
    assert alice(f"stat -c %a {state}").strip() == "700"
    print(machine.execute("journalctl --user-unit sysdeck-finder-scan -n 20 --no-pager 2>&1 || true")[1])
    machine.log("the index of the Finder was written under the closed unit: " + listing)
  '';
}
