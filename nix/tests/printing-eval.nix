{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: what the printing module turns on around CUPS, and what it leaves off.
#   - off, the default: no CUPS and no Avahi;
#   - on: CUPS without `cups-browsed`, which would make a queue of every printer that anyone on
#     the network announces (it follows Avahi by default in nixpkgs);
#   - discovery, on by default: Avahi resolving `.local`, UDP 5353 open for the answers, as the
#     option says, and nothing of this machine announced;
#   - discovery off: no Avahi and no port.
#   nix-build nix/tests/printing-eval.nix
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
  on = evaluate { programs.sysdeck.printing.enable = true; };
  quiet = evaluate { programs.sysdeck.printing = { enable = true; discovery.enable = false; }; };
  udp = config: config.networking.firewall.allowedUDPPorts;
in
assert lib.assertMsg (!off.services.printing.enable) "CUPS is on although printing is off";
assert lib.assertMsg (!off.services.avahi.enable) "Avahi is on although printing is off";
assert lib.assertMsg on.services.printing.enable "CUPS is off although printing is on";
assert lib.assertMsg (!on.services.printing.browsed.enable) "cups-browsed is on";
assert lib.assertMsg (on.services.avahi.enable && on.services.avahi.nssmdns4) "discovery has no Avahi";
assert lib.assertMsg on.services.avahi.openFirewall "the option says 5353 is open and it is not";
assert lib.assertMsg (lib.elem 5353 (udp on)) "UDP 5353 is not open for the answers of mDNS";
assert lib.assertMsg (!on.services.avahi.publish.enable) "this machine is announced";
assert lib.assertMsg (!quiet.services.avahi.enable) "Avahi is on although discovery is off";
assert lib.assertMsg (!quiet.services.printing.browsed.enable) "cups-browsed is on without discovery";
assert lib.assertMsg (!(lib.elem 5353 (udp quiet))) "5353 is open although discovery is off";
pkgs.runCommand "sysdeck-printing-eval" { } "touch $out"
