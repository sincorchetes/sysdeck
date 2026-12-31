{ config, lib, pkgs, ... }:

let
  cfg = config.services.sysdeckd;
  signals = cfg.signals;
  priority = cfg.priority;
  power = cfg.power;
  fans = cfg.fans;
  gpu = cfg.gpu;
  tui = config.programs.sysdeck;
  # The commit it is built from, for `sysdeck --version` (a build without `.git` cannot tell).
  revision = tui.revision;
  # One package holds the programs of the options that are on, so they are built once and nothing
  # else is compiled (`components.nix`).
  components = import ./components.nix { inherit config lib; };
  defaultPackage = pkgs.callPackage ./package.nix { inherit (components) crates panels; inherit revision; };
  bin = "${cfg.package}/bin";

  # The polkit actions the services ask about (`org.sysdeck.*`), installed where polkit
  # looks for them (share/polkit-1/actions of the system profile).
  polkitActions = pkgs.writeTextDir "share/polkit-1/actions/org.sysdeck.policy"
    (builtins.readFile ../data/polkit/org.sysdeck.policy);

  inherit (import ./service-lib.nix { inherit pkgs; }) serviceOf;
in
{
  imports = [
    ./keyring-module.nix
    ./ptrace-module.nix
    ./hardware-module.nix
    ./modules-module.nix
    ./settings
    ./small-services-module.nix
    ./clipboard-module.nix
    ./finder-module.nix
    ./printing-module.nix
    ./machines-module.nix
    ./zfs-module.nix
    ./backups-module.nix
    ./login-module.nix
    ./kiosk-module.nix
    ./wm-module.nix
    (lib.mkRemovedOptionModule [ "programs" "sysdeck" "desktop" "enable" ] ''
      The niri session was removed on 2026-12-12. Use programs.sysdeck.wm.session.enable, the
      session of sysdeck-wm, our own window manager.
    '')
  ];

  options.services.sysdeckd = {
    enable = lib.mkEnableOption "the sysdeck system service (sysdeckd)";

    package = lib.mkOption {
      type = lib.types.package;
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { inherit (components) crates panels; inherit revision; }";
      description = "The sysdeck package whose `sysdeckd` program the service runs.";
    };

    signals.enable = lib.mkEnableOption ''
      the sysdeck service that sends signals to the processes of other users
      (sysdeck-signalsd). It is a service of its own, with only CAP_KILL, and each
      signal asks an administrator for the password
    '';

    priority.enable = lib.mkEnableOption ''
      the sysdeck service that changes the niceness of processes of other users, or
      lowers it, which raises the priority (sysdeck-priorityd). It is a service of its
      own, with only CAP_SYS_NICE, and each change asks an administrator for the
      password
    '';

    power.enable = lib.mkEnableOption ''
      the sysdeck service that applies a power profile to the CPU and the platform
      (sysdeck-powerd). It has no capability: a udev rule lets its own user write the few
      files a profile sets, and each change asks an administrator for the password
    '';

    fans.enable = lib.mkEnableOption ''
      the sysdeck service that holds a fan at a speed, for a while at a time
      (sysdeck-fand). It has no capability: a udev rule lets its own user write the pwm files
      of the fans, a hold ends by itself after 90 seconds, nothing is held while the machine
      is hot, and each hold asks an administrator for the password
    '';

    gpu.enable = lib.mkEnableOption ''
      the sysdeck service that limits the power a graphics card may draw (sysdeck-gpud). It
      has no capability: a udev rule lets its own user write the power1_cap file of the cards,
      a limit stays inside what the chip itself says, and each limit asks an administrator for
      the password
    '';
  };

  options.programs.sysdeck = {
    enable = lib.mkEnableOption "the sysdeck terminal dashboard (the `sysdeck` command)";

    package = lib.mkOption {
      type = lib.types.package;
      default = defaultPackage;
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { inherit (components) crates panels; inherit revision; }";
      description = "The sysdeck package that provides the `sysdeck` command.";
    };

    revision = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = lib.literalExpression "inputs.sysdeck.rev";
      description = ''
        The commit of sysdeck that is built, for `sysdeck --version` and `sysdeck-wm --version`
        (and the report of a crash of the window manager). A build from the store has no `.git`
        to ask, so without this they say `unknown`. Only the first 8 digits of a hash are shown.
      '';
    };

    font = lib.mkOption {
      type = lib.types.listOf lib.types.package;
      default = [ (pkgs.callPackage ./icon-font.nix { }) ];
      defaultText = lib.literalExpression "[ (pkgs.callPackage ./icon-font.nix { }) ]";
      example = lib.literalExpression "[ pkgs.nerd-fonts.jetbrains-mono ]";
      description = ''
        The fonts installed so the icons of the modules are drawn. The default is the font of our
        own (`tools/icon-font`, SIL OFL), with just those icons. Put any Nerd Font here instead,
        or `[ ]` to install none (and bring your own, or use `ascii_icons`).
      '';
    };


    window.enable = lib.mkEnableOption ''
      `sysdeck-window` and its menu entries, sysdeck and sysdeck Terminal (it also installs the
      `sysdeck` command, which the window runs)
    '';

  };

  config = lib.mkMerge [
    (lib.mkIf (tui.enable || tui.window.enable) {
      environment.systemPackages = [ tui.package ];
      # The icons of the modules are Nerd Font symbols. This font has only those, so a terminal
      # that does not draw them with its own font finds them here, and the window of sysdeck
      # always does.
      fonts.packages = tui.font;
    })

    (lib.mkIf tui.window.enable {
      environment.systemPackages = [ (pkgs.callPackage ./window.nix { }) ];
    })

    (lib.mkIf (cfg.enable || signals.enable || priority.enable || power.enable || fans.enable || gpu.enable || config.services.sysdeckd.zfs.enable
      || config.services.sysdeckd.backups.enable
      || cfg.sysctl.enable || cfg.logind.enable) {
      security.polkit.enable = true;
      environment.systemPackages = [ polkitActions ];
    })

    # The units, the policy and the activation files of these services are the templates of
    # `packaging/` (`service-lib.nix`): their capabilities and their sandbox are written there, once.
    # A unit that D-Bus starts on demand has no `wantedBy`.
    (lib.mkIf cfg.enable (serviceOf {
      unit = "sysdeckd";
      bus = "org.sysdeck.Daemon1";
      user = "sysdeckd";
      description = "sysdeck system service";
      inherit bin;
    }))

    # The only service with CAP_KILL: it signals the processes of other users.
    (lib.mkIf signals.enable (serviceOf {
      unit = "sysdeck-signalsd";
      bus = "org.sysdeck.Signals1";
      user = "sysdeck-signals";
      description = "sysdeck service that signals processes";
      inherit bin;
    }))

    # The only service with CAP_SYS_NICE: it changes the niceness of the processes of other users.
    (lib.mkIf priority.enable (serviceOf {
      unit = "sysdeck-priorityd";
      bus = "org.sysdeck.Priority1";
      user = "sysdeck-priority";
      description = "sysdeck service that changes process priorities";
      inherit bin;
    }))

  ];
}
