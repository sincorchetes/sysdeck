{ config, lib, pkgs, ... }:

# The login manager of sysdeck on NixOS: the same two units, user and PAM services as
# `packaging/login` for the other distributions (a change is made in both places).
# EXPERIMENTAL. It never turns another login screen off: whoever tries it does, best in a
# `specialisation`, so the usual boot entry stays as it was (docs/design/login.md).
let
  cfg = config.programs.sysdeck.login;
  libexec = "${cfg.package}/libexec/sysdeck-login";
  keyboard = config.services.xserver.xkb;

  # cage with no Xwayland. Built with it, cage listens for X programs on a socket that any user of
  # the machine can connect to (an abstract one), and starts an X server as the user of the login
  # screen for the first that does. The package takes its wlroots under a name that has the
  # version in it.
  wlrootsOfCage = lib.findFirst (lib.hasPrefix "wlroots") null
    (lib.attrNames (lib.functionArgs pkgs.cage.override));
  cage = assert wlrootsOfCage != null; pkgs.cage.override {
    ${wlrootsOfCage} = pkgs.${wlrootsOfCage}.override { enableXWayland = false; };
  };

  kiosk = cfg.compositor == "sysdeck-kiosk";

  # The line that starts the compositor, as the script of the other distributions has it, and what it is
  # with the kiosk: the kiosk starts the program itself, with a socket of its own (`--serve`), and the
  # program is not given an X server it would not find (the kiosk makes none and sets no DISPLAY).
  cageLine = "exec /usr/bin/cage -s -m last -- env -u DISPLAY @LIBEXEC@/sysdeck-window --greeter";
  kioskLine = "exec ${config.programs.sysdeck.kiosk.package}/bin/sysdeck-kiosk --serve -- "
    + "env -u DISPLAY ${libexec}/${cfg.window} --greeter";

  # The script is the one of the other distributions, which start `sysdeck-window`: here the program
  # that draws the greeter is the one that was chosen, and the compositor too. The longer match goes first,
  # and what a match is replaced with is not looked at again, so the line of the kiosk is written whole.
  greeterCompositor = pkgs.writeTextFile {
    name = "sysdeck-greeter-compositor";
    executable = true;
    text = builtins.replaceStrings
      ([ "/usr/bin/cage" "@LIBEXEC@/sysdeck-window" "@LIBEXEC@/sysdeck-kiosk" "@LIBEXEC@" ]
        ++ lib.optional kiosk cageLine)
      ([ "${cage}/bin/cage" "${libexec}/${cfg.window}" "${config.programs.sysdeck.kiosk.package}/bin/sysdeck-kiosk" libexec ]
        ++ lib.optional kiosk kioskLine)
      (builtins.readFile ../packaging/login/greeter-compositor);
  };

  # What the two units have in common.
  ordering = {
    after = [ "systemd-user-sessions.service" "plymouth-quit-wait.service" "getty@tty1.service" ];
    conflicts = [ "getty@tty1.service" ];
    # A rebuild must not close the sessions that are open.
    restartIfChanged = false;
  };

  pamModule = name: "${config.security.pam.package}/lib/security/${name}.so";
in
{
  options.programs.sysdeck.login = {
    enable = lib.mkEnableOption ''
      the sysdeck login manager as the login screen (EXPERIMENTAL). Turn the other display
      managers off yourself, preferably only in a specialisation
    '';

    keyringUnlock = lib.mkEnableOption ''
      opening the keyring of the user with the password typed at the login (off by default; it
      hands that password to the user's own keyring service, see docs/design/keyring.md, "Stage 6").
      It needs a review by someone other than its author before it runs on a real machine
    '';

    compositor = lib.mkOption {
      type = lib.types.enum [ "cage" "sysdeck-kiosk" ];
      default = "cage";
      description = ''
        The compositor that shows the greeter. `cage` is the one that works on real machines.
        `sysdeck-kiosk` is the one that is to replace it (docs/design/kiosk.md): it draws nothing, it shows
        what the greeter draws with the processor, so it needs `window = "sysdeck-softwindow"` (the build
        fails with a message otherwise). It has been tried in a virtual machine
        (`nix/tests/login-kiosk.nix`) and not yet on a real machine. Its unit also has the limits of
        descriptors, memory and tasks that its audit asks for (`docs/design/kiosk-audit.md`, F2 and F3).
      '';
    };

    window = lib.mkOption {
      type = lib.types.enum [ "sysdeck-window" "sysdeck-softwindow" ];
      default = "sysdeck-window";
      description = ''
        The program that draws the greeter inside the compositor. `sysdeck-window` draws with the GPU
        (wgpu) and is the one that works on a real machine. `sysdeck-softwindow` draws with the
        processor and `wl_shm`, so the screen needs no GPU stack, and writes only the rows of the
        screen that changed (docs/design/kiosk.md, "The greeter with no GPU"): it is for the kiosk
        that is to replace `cage`. It is tried in a virtual machine under `cage` (`nix/tests/login-software.nix`)
        and has not been run on a real machine: its text has a fixed size, follows no scale of the
        screen and has no italic. Off by default.
      '';
    };

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.callPackage ./login-package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./login-package.nix { }";
      description = "The package with the programs of the login manager.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [{
      assertion = !kiosk || cfg.window == "sysdeck-softwindow";
      message = ''
        programs.sysdeck.login.compositor = "sysdeck-kiosk" shows what the greeter draws with the
        processor: it offers no GPU buffers, so the window that draws with the GPU cannot run on it
        (docs/design/kiosk.md). Set programs.sysdeck.login.window = "sysdeck-softwindow", or keep "cage".
      '';
    } {
      assertion = !(config.services.displayManager.gdm.enable
        || config.services.displayManager.sddm.enable
        || config.services.xserver.displayManager.lightdm.enable
        || config.services.greetd.enable);
      message = ''
        programs.sysdeck.login needs the screen for itself: set services.displayManager.gdm,
        services.displayManager.sddm, services.xserver.displayManager.lightdm and
        services.greetd to enable = false (lib.mkForce) where you enable it.
      '';
    }];

    # The switch that the worker looks for: a file of root that nobody else can write.
    environment.etc."sysdeck/keyring-login" = lib.mkIf cfg.keyringUnlock {
      text = "";
      mode = "0644";
    };

    users.users.sysdeck-greeter = {
      isSystemUser = true;
      group = "sysdeck-greeter";
      home = "/var/lib/sysdeck-greeter";
      description = "sysdeck login screen";
    };
    users.groups.sysdeck-greeter = { };

    hardware.graphics.enable = true;
    # logind asks polkit before it changes console: the way out with Ctrl+Alt+F3.
    security.polkit.enable = lib.mkDefault true;
    fonts.enableDefaultPackages = lib.mkDefault true;
    systemd.defaultUnit = "graphical.target";
    # The list of sessions, as greetd's module asks for it.
    services.displayManager.enable = lib.mkDefault true;
    # So a rebuild does not start a text console over the login screen.
    systemd.services."autovt@tty1".enable = false;

    security.pam.services.sysdeck-entry = {
      startSession = true;
      setLoginUid = true;
      allowNullPassword = false;
      failDelay = {
        enable = true;
        delay = 2000000;
      };
      enableGnomeKeyring = lib.mkDefault config.services.gnome.gnome-keyring.enable;
      # Nobody logs in as root, and it is said before any password is looked at: a right password
      # of root and a wrong one get the same answer. `required` and not `requisite`, so that the
      # password is still asked for and root is told no as anybody with a wrong one is. Its order
      # is below every rule of NixOS (they begin at 10100): some of those are `sufficient` (a
      # fingerprint, a key), and one that said yes first would end the stack before this is read.
      rules.auth.sysdeck-no-root = {
        order = 100;
        control = "required";
        modulePath = pamModule "pam_succeed_if";
        args = [ "uid" "ne" "0" "quiet" ];
      };
      # Refused here as well; the worker and the session helper refuse it too.
      rules.account.sysdeck-no-root = {
        order = config.security.pam.services.sysdeck-entry.rules.account.unix.order - 10;
        control = "required";
        modulePath = pamModule "pam_succeed_if";
        args = [ "uid" "ne" "0" "quiet" ];
      };
    };

    # The session of the login screen itself, opened by systemd (PAMName=). Only its own user.
    security.pam.services.sysdeck-greeter.text = ''
      auth     required ${pamModule "pam_succeed_if"} user = sysdeck-greeter quiet
      auth     required ${pamModule "pam_permit"}
      account  required ${pamModule "pam_succeed_if"} user = sysdeck-greeter quiet
      account  required ${pamModule "pam_permit"}
      password required ${pamModule "pam_deny"}
      session  required ${pamModule "pam_succeed_if"} user = sysdeck-greeter quiet
      session  required ${pamModule "pam_loginuid"}
      session  required ${pamModule "pam_env"} conffile=/etc/pam/environment readenv=0
      session  required ${config.systemd.package}/lib/security/pam_systemd.so
    '';

    systemd.services.sysdeck-entryd = ordering // {
      description = "sysdeck login manager";
      wantedBy = [ "graphical.target" ];
      aliases = [ "display-manager.service" ];
      # If it fails, the text console it replaced comes back.
      onFailure = [ "getty@tty1.service" ];
      environment = {
        LANG = config.i18n.defaultLocale;
        # NixOS keeps the sessions in a folder of its own.
        XDG_DATA_DIRS = "${config.services.displayManager.sessionData.desktops}/share";
      };
      serviceConfig = {
        ExecStart = "${libexec}/sysdeck-entryd 1";
        RuntimeDirectory = "sysdeck";
        RuntimeDirectoryMode = "0755";
        RuntimeDirectoryPreserve = "yes";
        # Stopping or restarting it does not kill the sessions that are open.
        KillMode = "process";
        # NO sandbox: the session of the user descends from this service and would inherit it.
      };
    };

    systemd.services.sysdeck-greeter = ordering // {
      description = "sysdeck login screen";
      partOf = [ "sysdeck-entryd.service" ];
      unitConfig = {
        # No start limit: the watch of the supervisor is the only one (packaging/login/units/sysdeck-greeter.service).
        StartLimitIntervalSec = 0;
      };
      # busctl and sed, for the keyboard of the machine.
      path = [ config.systemd.package pkgs.gnused ];
      environment = {
        HOME = "/var/lib/sysdeck-greeter";
        LANG = config.i18n.defaultLocale;
        XDG_SESSION_TYPE = "wayland";
        XDG_SESSION_CLASS = "greeter";
        XDG_SEAT = "seat0";
        XDG_VTNR = "1";
        # The keyboard of the configuration, unless systemd-localed says another.
        XKB_DEFAULT_LAYOUT = keyboard.layout;
        XKB_DEFAULT_VARIANT = keyboard.variant;
        XKB_DEFAULT_OPTIONS = keyboard.options;
      };
      serviceConfig = {
        # systemd opens the logind session, so the compositor gets the screen from logind.
        User = "sysdeck-greeter";
        PAMName = "sysdeck-greeter";
        TTYPath = "/dev/tty1";
        TTYReset = "yes";
        TTYVHangup = "yes";
        TTYVTDisallocate = "yes";
        StandardInput = "tty-fail";
        StandardOutput = "journal";
        StandardError = "journal";
        UtmpIdentifier = "tty1";
        UtmpMode = "user";
        StateDirectory = "sysdeck-greeter";
        WorkingDirectory = "/var/lib/sysdeck-greeter";
        ExecStartPre = "-+${pkgs.kbd}/bin/chvt 1";
        ExecStart = "${greeterCompositor}";
        # Never restarted by systemd: the supervisor brings it back when the session ends.
        Restart = "no";
        NoNewPrivileges = true;
        InaccessiblePaths = [ "-/home" "-/root" ];
        # The rest of the sandbox, the same as in `packaging/login/units/sysdeck-greeter.service` (it has
        # the reasons, and `nix/tests/units-security.nix` fails if the two differ). Nothing descends
        # from this unit, unlike the supervisor's. Strings, so that a line is written as there.
        CapabilityBoundingSet = "";
        RestrictNamespaces = true;
        RestrictSUIDSGID = true;
        RestrictRealtime = true;
        LockPersonality = true;
        SystemCallArchitectures = "native";
        UMask = "0077";
        RemoveIPC = true;
        ProtectClock = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        ProtectKernelModules = true;
        RestrictAddressFamilies = "AF_UNIX AF_NETLINK";
        IPAddressDeny = "any";
        # The file system and /proc: read-only but for the state and /run/user, where the compositor
        # makes its Wayland socket (the reasons are in the template).
        ProtectSystem = "strict";
        # Said by hand: next to the three options below, systemd leaves /run writable (the template).
        ReadOnlyPaths = [ "/run" ];
        ReadWritePaths = [ "/run/user" ];
        PrivateTmp = true;
        ProtectProc = "invisible";
        ProtectKernelTunables = true;
        ProtectControlGroups = true;
        # The system calls: what a service may do minus the groups that a login screen has no use
        # for, and a call that is not allowed fails with EPERM, it does not kill the process (the
        # reasons are in the template).
        SystemCallFilter = [
          "@system-service"
          "~@privileged @mount @debug @obsolete @raw-io @reboot @swap @cpu-emulation @clock @module"
        ];
        SystemCallErrorNumber = "EPERM";
      } // lib.optionalAttrs kiosk {
        # What the one client may cost the kiosk (docs/design/kiosk-audit.md): the descriptors that it
        # sends with a request are not bounded by the server (F2; the kiosk also counts them and ends
        # over 256), nor are the objects that it makes (F3). The limits are of the unit, which has
        # the kiosk and the greeter in it. A picture of 4K is 33 MB, and the greeter keeps three of
        # them and the kiosk two more, so a gigabyte is several times what a login screen uses.
        LimitNOFILE = 1024;
        MemoryMax = "1G";
        TasksMax = 64;
      };
    };
  };
}
