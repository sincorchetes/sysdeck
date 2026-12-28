{ config, options, lib, pkgs, ... }:

# The window manager of sysdeck: a command, and if asked an entry in the login screen
# (docs/design/compositor.md).
let
  cfg = config.programs.sysdeck.wm;
  keyboard = config.services.xserver.xkb;

  # The program that gives X to the session: the satellite, or the satellite behind the program
  # that confines it (docs/design/xwayland-confine.md). The compositor starts one program with the
  # display and the sockets as arguments, so the confined one is a script that adds the real one.
  confine = cfg.xwayland.confine;
  satellite = lib.getExe cfg.xwayland.package;
  confined = pkgs.writeShellScript "sysdeck-xwayland-satellite-confined" ''
    exec ${config.programs.sysdeck.package}/bin/sysdeck-xwayland-confine \
      ${lib.concatMapStrings (path: "--folder ${lib.escapeShellArg path} ") confine.extraFolders}${lib.concatMapStrings (path: "--device ${lib.escapeShellArg path} ") confine.extraDevices}${satellite} "$@"
  '';
  xwaylandProgram = lib.optionalString cfg.xwayland.enable (
    if confine.enable then "${confined}" else satellite
  );

  # The keyboard of the configuration, our lock screen and our bar, unless the user says
  # another.
  wrapped = pkgs.symlinkJoin {
    name = "sysdeck-wm-wrapped";
    paths = [ cfg.package ];
    nativeBuildInputs = [ pkgs.makeWrapper ];
    postBuild = ''
      wrapProgram $out/bin/sysdeck-wm \
        --set-default SYSDECK_WM_LOCKER ${lib.getExe cfg.lockPackage} \
        --set-default SYSDECK_WM_BAR ${lib.getExe cfg.barPackage} \
        --set-default SYSDECK_WM_NOTIFIER ${lib.getExe cfg.notifierPackage} \
        --set-default SYSDECK_WM_AGENT ${lib.getExe cfg.agentPackage} \
        --set-default SYSDECK_WM_SHOT ${lib.getExe cfg.shotPackage} \
        --set-default SYSDECK_WM_PORTAL ${lib.getExe cfg.portalPackage} \
        --set-default SYSDECK_WM_RECORD ${lib.getExe cfg.recordPackage} \
        --set-default SYSDECK_WM_CONFIRM ${lib.getExe cfg.confirmPackage} \
        --set-default SYSDECK_CLIPBOARD ${lib.getExe cfg.clipboardPackage} \
        --set-default SYSDECK_WM_XWAYLAND "${xwaylandProgram}" \
        ${lib.optionalString cfg.hdr.enable "--set-default SYSDECK_WM_HDR 1 "}${lib.optionalString (cfg.inputMethod != null) "--set-default SYSDECK_WM_INPUT_METHOD ${lib.getExe cfg.inputMethod} "}--set-default XCURSOR_THEME ${lib.escapeShellArg cfg.cursor.theme} \
        --set-default XCURSOR_SIZE ${toString cfg.cursor.size} \
        --suffix XCURSOR_PATH : ${cfg.cursor.package}/share/icons \
        --set-default XKB_DEFAULT_LAYOUT ${lib.escapeShellArg keyboard.layout} \
        --set-default XKB_DEFAULT_VARIANT ${lib.escapeShellArg keyboard.variant} \
        --set-default XKB_DEFAULT_OPTIONS ${lib.escapeShellArg keyboard.options}
    '';
  };
  session = pkgs.callPackage ./wm-session.nix {
    sysdeck-wm = wrapped;
    sysdeck = config.programs.sysdeck.package;
    inherit (cfg.session) lockMinutes;
    clipboard = config.programs.sysdeck.clipboard.enable;
  };
in
{
  options.programs.sysdeck.wm = {
    session.enable = lib.mkEnableOption ''
      the "sysdeck window manager" session in the login screen (EXPERIMENTAL; it enables the
      window manager too)
    '';

    session.noiseCancelling = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        A second microphone in PipeWire with the noise taken out of the first (RNNoise). The
        key of the microphone with waves changes between the two. It is there for every desktop
        of the machine.
      '';
    };

    session.lockMinutes = lib.mkOption {
      type = lib.types.nullOr (lib.types.ints.between 1 1440);
      default = 10;
      description = ''
        Minutes with no input after which the session locks the screen, where the user chose
        no time in the Power module. `null` for none: it still locks before sleeping.
      '';
    };

    enable = lib.mkEnableOption ''
      `sysdeck-wm`, the window manager of sysdeck (EXPERIMENTAL; run it from a terminal of your
      session). It also installs `sysdeck-window`, the terminal its Alt+Return opens
    '';

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./wm-package.nix { revision = config.programs.sysdeck.revision; };
      defaultText = lib.literalExpression "pkgs.callPackage ./wm-package.nix { revision = config.programs.sysdeck.revision; }";
      description = "The package with `sysdeck-wm`.";
    };

    lockPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./lock-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./lock-package.nix { }";
      description = "The package with `sysdeck-lock`, the lock screen.";
    };

    barPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./bar-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./bar-package.nix { }";
      description = "The package with `sysdeck-bar`, the bar at the top of the screen.";
    };

    notifierPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./notifyd-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./notifyd-package.nix { }";
      description = "The package with `sysdeck-notifyd`, which shows the notifications.";
    };

    agentPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./polkit-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./polkit-package.nix { }";
      description = "The package with `sysdeck-polkit`, which asks for passwords.";
    };

    shotPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./shot-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./shot-package.nix { }";
      description = "The package with `sysdeck-shot`, which keeps screenshots.";
    };

    portalPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./portal-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./portal-package.nix { }";
      description = ''
        The package with `xdg-desktop-portal-sysdeck`, which asks before the screen is shared.
        The compositor starts it, and `xdg-desktop-portal` uses it in a session of sysdeck.
      '';
    };

    confirmPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./confirm-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./confirm-package.nix { }";
      description = ''
        The package with `sysdeck-confirm`, the box in which the window manager asks before it
        records the screen when a file asked for it (the menu of the bar): the keys record at once.
      '';
    };

    recordPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./record-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./record-package.nix { }";
      description = ''
        The package with `sysdeck-record`, which records the screen to `~/Videos` with
        Ctrl+Print (and the sound too with Ctrl+Shift+Print).
      '';
    };

    cursor = {
      package = lib.mkPackageOption pkgs "adwaita-icon-theme" { };
      theme = lib.mkOption {
        type = lib.types.str;
        default = "Adwaita";
        description = "The cursor theme of the window manager, found in `cursor.package`.";
      };
      size = lib.mkOption {
        type = lib.types.ints.between 16 96;
        default = 24;
        description = "The size of the pointer on a screen with no scale.";
      };
    };

    xwayland = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = "X11 programs, games and Steam among them, through xwayland-satellite.";
      };
      package = lib.mkPackageOption pkgs "xwayland-satellite" { };

      confine = {
        enable = lib.mkEnableOption ''
          the satellite and the X server it starts confined with Landlock (EXPERIMENTAL, off by
          default): they can write only in a runtime folder of their own, the cache of Mesa and
          the devices of the graphics card, and not in the home nor among the sockets of the
          session. Reading is not held back yet. A kernel with no Landlock says so in the
          journal and runs them unconfined. See `docs/design/xwayland-confine.md`
        '';
        extraFolders = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [ ];
          example = [ "/home/me/.cache/nvidia" ];
          description = ''
            More folders they may write, for the cache of a driver or a game. Each must exist
            when X starts, or X does not start.
          '';
        };
        extraDevices = lib.mkOption {
          type = lib.types.listOf lib.types.str;
          default = [ ];
          example = [ "/dev/nvidia-modeset" ];
          description = ''
            More device files, or folders of them, that they may write and give `ioctl`. The
            nodes of `/dev/dri`, `/dev/udmabuf`, `/dev/null` and those named `nvidia*` are
            already there. Each must exist when X starts.
          '';
        };
      };
    };

    hdr.enable = lib.mkEnableOption ''
      HDR10 on the monitors that say in their EDID that they take PQ and BT.2020 (EXPERIMENTAL, off
      by default: it sets `SYSDECK_WM_HDR=1` for the window manager). A monitor that does not take it,
      or that the card refuses, stays in SDR, and the window manager says why once in its log
      (`journalctl -t sysdeck-wm -b | grep -i hdr`). The variable of the environment of the session
      still wins, so `SYSDECK_WM_HDR=0` turns it off for one session. See `docs/design/color.md`
    '';

    inputMethod = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      example = lib.literalExpression "pkgs.fcitx5";
      description = ''
        The input method of the session (to write in Chinese, Japanese, Korean, or with dead
        keys it takes over), which the window manager starts with a connection of its own. It is
        the only program that is given `input-method` and `virtual-keyboard`, which type for the
        user. None by default: nothing may type for another program.
      '';
    };

    clipboardPackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./clipboard-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./clipboard-package.nix { }";
      description = "The package with `sysdeck-clipboard`, which keeps what was copied.";
    };
  };

  config = lib.mkMerge [
  {
    # Without the session nothing reads that time, and the screen would never lock by itself.
    warnings = lib.optional
      (!cfg.session.enable
        && options.programs.sysdeck.wm.session.lockMinutes.highestPrio
        < (lib.mkOptionDefault null).priority)
      ''
        programs.sysdeck.wm.session.lockMinutes is set but programs.sysdeck.wm.session.enable
        is not: it does nothing, and the screen will not lock by itself.
      '';
  }

  (lib.mkIf cfg.session.enable {
    programs.sysdeck.wm.enable = true;
    services.displayManager.sessionPackages = [ session ];
    systemd.packages = [ session ];
    # `sysdeck-sessiond` asks it for the power supply and the lid.
    services.upower.enable = lib.mkDefault true;
  })

  (lib.mkIf (cfg.session.enable && cfg.session.noiseCancelling) {
    services.pipewire.extraLadspaPackages = [ pkgs.rnnoise-plugin ];
    services.pipewire.extraConfig.pipewire."90-sysdeck-noise-cancel"=
      import ./noise-cancel.nix;
  })

  (lib.mkIf cfg.enable {
    environment.systemPackages = [ wrapped ];
    # Notifications draw emoji in color.
    fonts.packages = [ pkgs.noto-fonts-color-emoji ];
    # Its terminal is sysdeck's own window.
    programs.sysdeck.window.enable = true;
    # Programs ask for the screen through `xdg-desktop-portal`, which here is backed by ours.
    xdg.portal = {
      enable = lib.mkDefault true;
      extraPortals = [ cfg.portalPackage ];
      configPackages = [ cfg.portalPackage ];
    };
    # logind asks polkit before it changes console (Ctrl+Alt+F1 to F12).
    security.polkit.enable = lib.mkDefault true;
    # Only authentication is asked of it, with a wait after a wrong password.
    security.pam.services.sysdeck-lock.failDelay = {
      enable = true;
      delay = 2000000;
    };
  })
  ];
}
