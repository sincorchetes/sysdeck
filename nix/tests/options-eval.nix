{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: it evaluates the options of the module and checks what each one turns on
# (and that what is off turns on nothing), without building any program.
#   nix-build nix/tests/options-eval.nix
let
  inherit (pkgs) lib;
  eval = extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix extra ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
    };
  }).config;

  panels = (builtins.fromTOML (builtins.readFile ../../crates/sysdeck/Cargo.toml)).features.default;
  dbusNames = c: map (p: p.name) c.services.dbus.packages;
  crates = c: lib.filter (f: f != "--package") c.programs.sysdeck.package.cargoBuildFlags;

  # Only the dashboard: nothing else may be on, built or started.
  minimal = eval { programs.sysdeck.enable = true; };
  # Everything the module can turn on, off by default.
  everything = eval {
    programs.sysdeck = {
      enable = true;
      printing.enable = true;
      machines = { enable = true; tpm.enable = true; };
      clipboard.enable = true;
      keyring.secretService.enable = true;
    };
    services.sysdeckd = { enable = true; sysctl.enable = true; logind.enable = true; };
  };
  # One panel only.
  one = eval {
    programs.sysdeck = {
      enable = true;
      modules = lib.genAttrs (lib.filter (n: n != "firewall") panels) (_: false);
    };
  };
  # The only panel is turned off.
  none = eval { programs.sysdeck = { enable = true; modules = lib.genAttrs panels (_: false); }; };

  failed = c: lib.any (a: !a.assertion) c.assertions;

  checks = {
    "minimal: no printing" = !minimal.services.printing.enable;
    "minimal: no libvirt" = !minimal.virtualisation.libvirtd.enable;
    "minimal: no avahi" = !minimal.services.avahi.enable;
    "minimal: no service user" = !(minimal.users.users ? sysdeck-sysctl) && !(minimal.users.users ? sysdeckd);
    "minimal: builds the dashboard and the keyring only" = crates minimal == [ "sysdeck" "sysdeck-keyringd" "sysdeck-owners" ];
    "minimal: every panel" = minimal.programs.sysdeck.package.buildFeatures == [ ];

    "everything: printing" = everything.services.printing.enable && everything.services.avahi.enable;
    "everything: printingd is built and started by a graphical session" =
      lib.elem "sysdeck-printingd" (crates everything)
      && everything.systemd.user.services.sysdeck-printingd.wantedBy == [ "graphical-session.target" ];
    "minimal: no printingd" = !(lib.elem "sysdeck-printingd" (crates minimal))
      && !(minimal.systemd.user.services ? sysdeck-printingd);
    "everything: cups-pk-helper on the bus" = lib.any (n: lib.hasPrefix "cups-pk-helper" n) (dbusNames everything);
    "everything: libvirt and libvirt-dbus" =
      everything.virtualisation.libvirtd.enable && everything.virtualisation.libvirtd.qemu.swtpm.enable
      && lib.any (n: lib.hasPrefix "libvirt-dbus" n) (dbusNames everything);
    "everything: sysctl and logind users" =
      everything.users.users.sysdeck-sysctl.isSystemUser && everything.users.users.sysdeck-logind.isSystemUser;
    "everything: tmpfiles of the written files" =
      lib.any (lib.hasPrefix "f /etc/sysctl.d/90-sysdeck.conf") everything.systemd.tmpfiles.rules;
    "everything: secret service switch" =
      everything.systemd.user.services.sysdeck-keyringd.environment.SYSDECK_KEYRING_SECRET_SERVICE == "1";
    "everything: clipboardd is built" = lib.elem "sysdeck-clipboardd" (crates everything);
    "everything: the services are built" =
      lib.all (c: lib.elem c (crates everything)) [ "sysdeckd" "sysdeck-sysctld" "sysdeck-logindd" ];
    "everything: nothing asserts" = !failed everything;

    "keyring: secret service off by default" =
      !(minimal.systemd.user.services.sysdeck-keyringd.environment ? SYSDECK_KEYRING_SECRET_SERVICE);

    "one panel: only that feature" = one.programs.sysdeck.package.buildFeatures == [ "sysdeck/firewall" ]
      && one.programs.sysdeck.package.buildNoDefaultFeatures;
    "no panel: refused" = failed none;
  };
  broken = lib.attrNames (lib.filterAttrs (_: ok: !ok) checks);
in
assert lib.assertMsg (broken == [ ]) "failed: ${builtins.toJSON broken}";
pkgs.runCommand "sysdeck-options-eval" { } "touch $out"
