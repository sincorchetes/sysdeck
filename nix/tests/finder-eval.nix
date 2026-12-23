{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: what NixOS installs for the Finder is what `packaging/user/` says.
#   - off, the default: no unit, no timer and no crate is built for it;
#   - on: the service and the timer are the templates with the folder of the programs and the interval
#     filled in, line for line, and the timer is enabled (a unit of a package is not, by itself);
#   - the interval is only what a timer can take (`30min`, `2h`), so a typo is an error of the
#     configuration and not a timer that never fires.
#   nix-build nix/tests/finder-eval.nix
let
  inherit (pkgs) lib;
  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin";

  evaluate = extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix extra ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck.package = notBuilt;
      programs.sysdeck.enable = true;
    };
  }).config;

  off = evaluate { };
  on = evaluate { programs.sysdeck.finder.enable = true; };
  every = evaluate { programs.sysdeck.finder = { enable = true; interval = "2h"; }; };

  unitsOf = config: lib.findFirst (p: p.name == "sysdeck-finder-scan-units") null config.systemd.packages;
  tryInterval = value: (builtins.tryEval (evaluate {
    programs.sysdeck.finder = { enable = true; interval = value; };
  }).programs.sysdeck.finder.interval).success;

  units = unitsOf on;
  checked = pkgs.runCommand "sysdeck-finder-eval" { } ''
    service=${units}/lib/systemd/user/sysdeck-finder-scan.service
    timer=${units}/lib/systemd/user/sysdeck-finder-scan.timer
    ${lib.optionalString (units == null) "exit 1"}
    grep -qx 'ExecStart=${notBuilt}/bin/sysdeck-finder-scan' $service
    grep -qx 'Type=oneshot' $service
    grep -qx 'Nice=19' $service
    grep -qx 'IOSchedulingClass=idle' $service
    grep -qx 'MemoryMax=512M' $service
    grep -qx 'OnUnitInactiveSec=30min' $timer
    grep -qx 'ConditionACPower=true' $timer
    ! grep -qE '@[A-Z]+@' $service $timer
    touch $out
  '';
  every2h = pkgs.runCommand "sysdeck-finder-eval-interval" { } ''
    grep -qx 'OnUnitInactiveSec=2h' ${unitsOf every}/lib/systemd/user/sysdeck-finder-scan.timer
    touch $out
  '';
in
assert lib.assertMsg (unitsOf off == null) "the Finder installs units although it is off";
assert lib.assertMsg (!(off.systemd.user.timers ? sysdeck-finder-scan)) "the timer is there although it is off";
assert lib.assertMsg (unitsOf on != null) "the Finder installs no units when it is on";
assert lib.assertMsg (on.systemd.user.timers.sysdeck-finder-scan.wantedBy == [ "timers.target" ]) "the timer is not enabled";
assert lib.assertMsg (tryInterval "45min" && tryInterval "2h" && tryInterval "1min") "a good interval is refused";
assert lib.assertMsg (!(tryInterval "0min") && !(tryInterval "30") && !(tryInterval "30 min") && !(tryInterval "soon") && !(tryInterval "")) "a bad interval is accepted";
pkgs.runCommand "sysdeck-finder-eval-all" { } ''
  ls ${checked} ${every2h} > /dev/null
  touch $out
''
