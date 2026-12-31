{ config, lib, ... }:

# Part 5 of N-01 (docs/design/keyring.md, "The door"): `kernel.yama.ptrace_scope = 2`, so that only
# a process with `CAP_SYS_PTRACE` may trace another one or write to its memory through
# `/proc/<pid>/mem`. It closes what the door leaves open: a program of the user that starts an owner
# (the panel, the bar, a box) and writes into it between the `exec` and the moment the owner makes
# its memory private. It is a policy of the whole machine, so it is off by default.
let
  cfg = config.programs.sysdeck.ptraceAdminOnly;
in
{
  options.programs.sysdeck.ptraceAdminOnly.enable = lib.mkEnableOption ''
    `kernel.yama.ptrace_scope = 2`: only root (a process with `CAP_SYS_PTRACE`) may trace a process
    or write to its memory. It keeps a program of the user from writing into an owner of the services
    of sysdeck that it started itself, before that owner makes its memory private
    (docs/design/keyring.md, "The door"). It costs the user `gdb`, `strace` and every other debugger
    run as the user, also on a program the debugger starts itself, and the crash handlers that trace
    their own program (the exceptions of `PR_SET_PTRACER` no longer count). Reading `/proc/<pid>/exe`,
    which the probe of `sysdeck-owners` does, is not affected. A value that the Sysctl panel writes
    to `/etc/sysctl.d/90-sysdeck.conf` comes after this one and wins at the next boot
  '';

  config = lib.mkIf cfg.enable {
    boot.kernel.sysctl."kernel.yama.ptrace_scope" = 2;
  };
}
