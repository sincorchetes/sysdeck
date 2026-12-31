{ pkgs ? import <nixpkgs> { } }:

# `programs.sysdeck.ptraceAdminOnly.enable` on a real kernel (part 5 of N-01, docs/design/keyring.md,
# "The door"): with it a program of the user can no longer write into the memory of a program it
# started (`/proc/<pid>/mem`, which needs the right of `ptrace`), and it can still read which file
# another program of the user runs (`/proc/<pid>/exe`, which the probe of `sysdeck-owners` reads).
# Without it, the first is open to an ancestor, which is what the option closes. No program of
# sysdeck is built: only the option is on.
#   nix-build nix/tests/ptrace-scope.nix
let
  node = enable: { ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck.ptraceAdminOnly.enable = enable;
    users.users.alice = { isNormalUser = true; uid = 1000; };
  };
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-ptrace-scope";

  nodes = {
    closed = node true;
    open = node false;
  };

  testScript = ''
    import shlex
    as_alice = lambda machine, cmd: machine.execute("su alice -s /run/current-system/sw/bin/bash -c " + shlex.quote("{ " + cmd + "; } 2>&1"))
    # A child of the shell, written to by its parent as an ancestor that started an owner would.
    WRITE_CHILD = "sleep 30 & p=$!; exec 3>/proc/$p/mem && echo opened; kill $p"
    # Another program of the same user, not a child: which file it runs, as the probe asks.
    READ_OTHER = "readlink /proc/$(pgrep -u alice -x sleep | head -1)/exe"

    start_all()
    for machine in (closed, open):
        machine.wait_for_unit("multi-user.target")

    assert closed.succeed("sysctl -n kernel.yama.ptrace_scope").strip() == "2"
    assert open.succeed("sysctl -n kernel.yama.ptrace_scope").strip() == "1"

    status, out = as_alice(closed, WRITE_CHILD)
    assert "opened" not in out and "Permission denied" in out, (status, out)
    status, out = as_alice(open, WRITE_CHILD)
    assert "opened" in out, (status, out)

    for machine in (closed, open):
        machine.succeed("su alice -s /run/current-system/sw/bin/bash -c 'setsid sleep 600 < /dev/null > /dev/null 2>&1 &'")
        machine.wait_until_succeeds("pgrep -u alice -x sleep")
        status, out = as_alice(machine, READ_OTHER)
        # `sleep` is a link to the one program of coreutils, which is the file it runs.
        assert status == 0 and out.strip().startswith("/nix/store/") and "coreutils" in out, (machine.name, status, out)
  '';
}
