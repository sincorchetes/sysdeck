{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: `programs.sysdeck.wm.hdr.enable` is what puts `SYSDECK_WM_HDR=1` in the
# wrapper of `sysdeck-wm`, and nothing else does.
#   - off (the default), the wrapper does not mention the variable at all, so the window manager
#     is what it was;
#   - on, it is a default (`--set-default`), so the environment of the session still wins and
#     `SYSDECK_WM_HDR=0` turns it off for one session;
#   - the rest of the wrapper (the bar, the lock screen, the cursor) is the same in both.
#   nix-build nix/tests/wm-hdr-eval.nix
let
  inherit (pkgs) lib;
  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin";

  evaluate = extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      # Not built: the test reads only the text of the wrapper.
      programs.sysdeck.package = notBuilt;
      programs.sysdeck.wm = { enable = true; } // extra;
    };
  }).config;

  wrapper = config:
    (lib.findFirst (package: package.name == "sysdeck-wm-wrapped") null
      config.environment.systemPackages).buildCommand;

  off = wrapper (evaluate { });
  on = wrapper (evaluate { hdr.enable = true; });
  contains = needle: text: lib.hasInfix needle text;
  withoutHdr = lib.replaceStrings [ "--set-default SYSDECK_WM_HDR 1 " ] [ "" ] on;
in
assert lib.assertMsg (off != null && on != null) "the wrapper of sysdeck-wm is not installed";
assert lib.assertMsg (!(contains "SYSDECK_WM_HDR" off)) "the wrapper says HDR although it was not asked for";
assert lib.assertMsg (contains "--set-default SYSDECK_WM_HDR 1 " on) "the wrapper does not set SYSDECK_WM_HDR";
assert lib.assertMsg (!(contains "--set SYSDECK_WM_HDR" on)) "the variable must be a default, not forced";
assert lib.assertMsg (withoutHdr == off) "asking for HDR changed more than the variable";
pkgs.runCommand "sysdeck-wm-hdr-eval" { } "touch $out"
