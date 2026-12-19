{ config, lib, pkgs, ... }:

# What the printing module of sysdeck needs (docs/design/printing.md): CUPS, whose socket
# `sysdeck-ipp` speaks IPP over; `cups-pk-helper`, which does the administration for an
# unprivileged user after asking polkit (no process of sysdeck is put in the admin group of CUPS);
# and Avahi, to find the printers of the network. Off by default: nothing of it is installed or
# started unless it is turned on, `sysdeck-printingd` (the user service the bar, the notices and the
# jobs window read) included. The panel itself is `programs.sysdeck.modules.printing`.
let
  tui = config.programs.sysdeck;
  cfg = tui.printing;
  # `sysdeck-printing-jobs` is in the package of the windows over the screen, which it shares.
  boxes = pkgs.callPackage ./keyring-prompt-package.nix { };

  # The user service of the session: the unit of `packaging/user/` with the folder of the programs
  # filled in.
  unit = pkgs.runCommand "sysdeck-printingd-unit" { } ''
    mkdir -p $out/lib/systemd/user
    sed 's|@BINDIR@|${tui.package}/bin|g' ${../packaging/user/sysdeck-printingd.service.in} \
      > $out/lib/systemd/user/sysdeck-printingd.service
  '';
in
{
  options.programs.sysdeck.printing = {
    enable = lib.mkEnableOption ''
      CUPS and `cups-pk-helper`, for the Printing panel. It turns on `services.printing`
    '';

    discovery.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Avahi with `.local` name resolution, to find the printers of the network (mDNS and
        DNS-SD). Turn it off on a machine that has only printers it was told about. It opens no
        port of the firewall.
      '';
    };
  };

  config = lib.mkIf cfg.enable (lib.mkMerge [
    {
      services.printing.enable = true;
      # Administration for a user goes through polkit (`org.opensuse.cupspkhelper.mechanism.*`).
      security.polkit.enable = true;
      services.dbus.packages = [ pkgs.cups-pk-helper ];
      # Its policy file (`share/polkit-1/actions`) is found in the system profile.
      environment.systemPackages = [ pkgs.cups-pk-helper ];
    }
    # `sysdeck-printingd`: what the user sees of CUPS, followed once for every program of sysdeck.
    # Any graphical session starts it, since it needs no compositor of sysdeck.
    {
      systemd.packages = [ unit ];
      environment.systemPackages = [ boxes ];
      systemd.user.services.sysdeck-printingd.wantedBy = [ "graphical-session.target" ];
    }
    (lib.mkIf cfg.discovery.enable {
      services.avahi = {
        enable = lib.mkDefault true;
        nssmdns4 = lib.mkDefault true;
      };
    })
  ]);
}
