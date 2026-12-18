{ config, lib, pkgs, ... }:

# What the printing module of sysdeck needs (docs/design/printing.md): CUPS, whose socket
# `sysdeck-ipp` speaks IPP over; `cups-pk-helper`, which does the administration for an
# unprivileged user after asking polkit (no process of sysdeck is put in the admin group of CUPS);
# and Avahi, to find the printers of the network. Off by default: nothing of it is installed or
# started unless it is turned on. The panel itself is `programs.sysdeck.modules.printing`.
let
  cfg = config.programs.sysdeck.printing;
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
    (lib.mkIf cfg.discovery.enable {
      services.avahi = {
        enable = lib.mkDefault true;
        nssmdns4 = lib.mkDefault true;
      };
    })
  ]);
}
