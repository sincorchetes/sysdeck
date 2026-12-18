{ config, lib, pkgs, ... }:

# What the virtual machines module of sysdeck is designed to need (docs/design/machines.md; the
# panel is not built yet): libvirt, `libvirt-dbus` (the `org.libvirt` service of the system bus,
# which asks polkit for each call) and a viewer. Off by default, and the options here only name
# what the design lists, so they are the first thing to review when the panel arrives.
let
  cfg = config.programs.sysdeck.machines;
in
{
  options.programs.sysdeck.machines = {
    enable = lib.mkEnableOption ''
      libvirt with `libvirt-dbus` and a viewer, for the Machines panel (designed, not built yet).
      It turns on `virtualisation.libvirtd`
    '';

    tpm.enable = lib.mkEnableOption "a virtual TPM for the machines (`swtpm`), for Windows 11 guests";

    viewer = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = pkgs.virt-viewer;
      defaultText = lib.literalExpression "pkgs.virt-viewer";
      description = "The program that shows the screen of a machine (`remote-viewer`). `null` for none.";
    };

    anyUserMayCall = lib.mkEnableOption ''
      letting any local user call `libvirt-dbus` (the contract of `machines.md`). **Off by default, and it should stay off:** the gate is the group `libvirtd` alone. Off,
      only root and the group `libvirtd` can call it, which is the package's default, and which
      already gives that group control of libvirt: add users to it on purpose. On, libvirt asks polkit
      (`access_drivers = [ "polkit" ]` is set, or nothing would be asked): reads are allowed and
      changes refused. **Known limit** (`nix/tests/machines-any-user.nix`): `libvirt-dbus` does not
      pass the caller on to libvirt (version 1.4.1), so polkit judges its service account, `libvirtdbus`, and per-user polkit rules do not work through it: a rule
      for one user does nothing, while a rule for `libvirtdbus` lets every local user in.
    '';
  };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    {
      virtualisation.libvirtd.enable = true;
      # The package names its user in the D-Bus policy and in the activation file, and dbus-broker
      # refuses both when the user is not in the user database (a `DynamicUser` is not, found by
      # the VM test): a static user of that name, which the unit then uses.
      users.users.libvirtdbus = { isSystemUser = true; group = "libvirtdbus"; description = "libvirt-dbus"; };
      users.groups.libvirtdbus = { };
      security.polkit.enable = true;
      # The package brings its unit, its D-Bus policy and activation file, and the polkit rule that
      # lets its own user manage libvirt (the user is then judged by the actions `org.libvirt.api.*`).
      services.dbus.packages = [ pkgs.libvirt-dbus ];
      systemd.packages = [ pkgs.libvirt-dbus ];
      environment.systemPackages = [ pkgs.libvirt-dbus ] ++ lib.optional (cfg.viewer != null) cfg.viewer;
    }
    (lib.mkIf cfg.tpm.enable {
      virtualisation.libvirtd.qemu.swtpm.enable = true;
    })
    (lib.mkIf cfg.anyUserMayCall {
      # Without this, libvirtd does not ask polkit about the API at all (its access driver is
      # `none`), and every local user the bus lets through would be allowed to do anything:
      # found by `nix/tests/machines-any-user.nix`. With it, each call is judged by polkit for
      # the user who made it.
      virtualisation.libvirtd.extraConfig = ''
        access_drivers = [ "polkit" ]
      '';
      services.dbus.packages = [
        (pkgs.writeTextDir "share/dbus-1/system.d/org.sysdeck.libvirt-any-user.conf" ''
          <!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
           "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
          <busconfig>
            <policy context="default">
              <allow send_destination="org.libvirt"/>
            </policy>
          </busconfig>
        '')
      ];
    })
  ]);
}
