{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: for every service of sysdeck that the module runs as a unit of its own, the
# unit that NixOS installs is the template of `packaging/systemd` with the folder of the programs
# filled in, line for line, so its hardening (CapabilityBoundingSet, AmbientCapabilities,
# SystemCallFilter, the sandbox, ReadWritePaths...) is written in one place and cannot drift. It also
# checks that no unit of those services is written again in Nix.
#   nix-build nix/tests/units-eval.nix
let
  inherit (pkgs) lib;
  services = [
    "sysdeckd"
    "sysdeck-signalsd"
    "sysdeck-priorityd"
    "sysdeck-powerd"
    "sysdeck-fand"
    "sysdeck-gpud"
    "sysdeck-sysctld"
    "sysdeck-logindd"
  ];

  config = (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      # Not built: the test reads only where the units point.
      services.sysdeckd.package = notBuilt;
      programs.sysdeck.package = notBuilt;
      services.sysdeckd = {
        enable = true;
        signals.enable = true;
        priority.enable = true;
        power.enable = true;
        fans.enable = true;
        gpu.enable = true;
        sysctl.enable = true;
        logind.enable = true;
      };
    };
  }).config;

  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin";
  written = lib.filter (unit: config.systemd.services ? ${unit}) services;
  bin = "${config.services.sysdeckd.package}/bin";
  packages = map toString config.systemd.packages;
in
assert lib.assertMsg (written == [ ])
  "units written again in Nix instead of the templates: ${toString written}";
pkgs.runCommand "sysdeck-units-eval" { } ''
  fail=0
  for unit in ${toString services}; do
    found=
    for package in ${toString packages}; do
      [ -e "$package/lib/systemd/system/$unit.service" ] && found="$package/lib/systemd/system/$unit.service"
    done
    if [ -z "$found" ]; then echo "$unit: no unit comes from a package" >&2; fail=1; continue; fi
    sed 's|@LIBEXECDIR@|${bin}|g' ${../../packaging/systemd}/$unit.service.in > expected
    if ! diff -u expected "$found"; then echo "$unit: differs from its template" >&2; fail=1; fi
    # The keys of hardening that every unit has, so an empty template cannot pass.
    for key in NoNewPrivileges= ProtectSystem=strict CapabilityBoundingSet= SystemCallArchitectures=; do
      grep -q "^$key" "$found" || { echo "$unit: no $key" >&2; fail=1; }
    done
  done
  [ $fail = 0 ]
  touch $out
''
