{ config, lib, pkgs, ... }:

# `config.toml` of sysdeck itself, as typed options. The names, the keys and the bounds are those
# of `sysdeck_core::config` and the modules it uses (`clipboard_settings`, `bar_indicators`,
# `bar_tray`, `wallpaper`, `session_power`, `terminal`, `notifications`, `favorite_app`, `user_profile`, `app_gpu`): the Rust code
# silently drops what is out of bounds, and here it is an error when the configuration is built.
let
  inherit (lib) mkOption types;
  cfg = config.programs.sysdeck.settings;

  id = types.strMatching "[a-z0-9-]{1,32}";
  # `favorite_app::valid_name`: 1 to 48 bytes, no control character, nothing around it.
  nameOf = max: types.addCheck types.str (s:
    s != "" && builtins.stringLength s <= max && s == lib.trim s
    && builtins.match ".*[[:cntrl:]].*" s == null) // { description = "a name of 1 to ${toString max} characters"; };
  name48 = nameOf 48;
  desktopId = types.addCheck types.str (s:
    builtins.match "[A-Za-z0-9._-]{1,96}" s != null && lib.hasSuffix ".desktop" s
    && !(lib.hasInfix ".." s)) // { description = "a desktop entry id such as firefox.desktop"; };
  program = types.addCheck types.str (s:
    builtins.stringLength s <= 256 && s != "." && s != ".."
    && (builtins.match "[A-Za-z0-9._+-]+" s != null
      || (lib.hasPrefix "/" s && !(lib.hasSuffix "/" s) && !(lib.elem ".." (lib.splitString "/" s))
        && builtins.match ".*[[:cntrl:]].*" s == null)))
    // { description = "an absolute path or a bare executable name"; };
  token = types.addCheck types.str (s:
    s != "" && builtins.stringLength s <= 256 && builtins.match ".*[[:cntrl:]].*" s == null)
    // { description = "a word of up to 256 characters"; };
  pci = types.strMatching "[0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\\.[0-7]";

  action = types.enum [ "nothing" "suspend" "hibernate" "power-off" ];
  minutes = types.ints.between 1 1440;
  nullable = type: mkOption { type = types.nullOr type; default = null; };
  nullableDoc = type: description: mkOption { inherit description; type = types.nullOr type; default = null; };

  choices = types.submodule { options = {
    lid = nullableDoc action "What closing the lid does.";
    idle = nullableDoc action "What is done after `idleMinutes` with no input.";
    idle_minutes = nullableDoc minutes "Minutes with no input before `idle`.";
    lock_minutes = nullableDoc minutes "Minutes with no input before the screen is locked.";
    dim_minutes = nullableDoc (types.ints.between 0 1440) "Minutes with no input before the screen is dimmed; 0 is never.";
    power_button = nullableDoc action "What the power button does.";
  }; };

  profile = types.submodule { options = {
    name = mkOption { type = nameOf 32; description = "The name, 1 to 32 characters."; };
    system = nullable (types.enum [ "full-performance" "performance" "balanced" "power-save" ]);
    usb_autosuspend = nullable types.bool;
    sata_link_power = nullable types.bool;
    charge = nullable (types.enum [ "full" "limit-80" "bypass" ]);
  }; };

  favorite = types.submodule { options = {
    name = mkOption { type = name48; description = "The name shown in the Apps panel."; };
    program = mkOption { type = program; description = "The program to start."; };
    args = mkOption { type = types.addCheck (types.listOf token) (l: builtins.length l <= 16); default = [ ]; description = "At most 16 arguments."; };
    terminal = mkOption { type = types.bool; default = false; description = "Whether it runs in the Terminal."; };
  }; };

  roles = [ "base" "surface" "text" "accent" "muted" "good" "warn" "bad" ];
  # `wallpaper::valid_image_path`: absolute, at most 4096 bytes, no control character, no `..`.
  imagePath = types.addCheck types.str (s:
    lib.hasPrefix "/" s && !(lib.hasSuffix "/" s) && builtins.stringLength s <= 4096
    && !(lib.elem ".." (lib.splitString "/" s)) && builtins.match ".*[[:cntrl:]].*" s == null)
    // { description = "an absolute path without `..`"; };

  indicators = [ "record" "vpn" "ethernet" "wifi" "bluetooth" "player" "sound" "profile" "keyring" "clipboard" "printing" "power" ];
  place = types.enum [ "left" "center" "right" ];
in
{
  options.programs.sysdeck.settings = {
    enable = lib.mkEnableOption ''
      rendering `config.toml` of sysdeck to `/etc/sysdeck/config.toml`. sysdeck reads that file
      as the system-wide default, read-only, under the file of the user
      (`~/.config/sysdeck/config.toml`): for each top-level key the user's value wins when the
      user's file has it, and the default's is used otherwise. Nothing is linked or written into a
      home; the Settings panel writes only the user's file and never copies these values into it
    '';

    check = mkOption {
      type = types.bool;
      default = true;
      description = ''
        Whether the build runs `sysdeck --check-config` (the program's own reader) on the rendered
        file, so a value that sysdeck would drop or ignore fails the build. It needs the `sysdeck`
        program, so it applies only when `programs.sysdeck.enable`, `window.enable` or `wm.enable`
        is on. Turn it off only to evaluate the options without building the program.
      '';
    };

    profile = nullableDoc id "The color profile, by key. Nothing: the one that suits the terminal.";
    ascii_icons = nullableDoc types.bool "Whether the icons are plain letters.";
    folded = mkOption { type = types.bool; default = false; description = "Whether the list of panels is folded to its icons."; };
    disabled = mkOption {
      type = types.addCheck (types.listOf id) (l: builtins.length l <= 64 && !(lib.elem "settings" l));
      default = [ ];
      description = "Ids of the panels turned off at run time (at most 64; `settings` cannot be).";
    };
    auto_power = nullableDoc types.bool "Whether the power profile follows the supply on a laptop.";
    power_profiles = mkOption {
      type = types.addCheck (types.listOf profile) (l: builtins.length l <= 8);
      default = [ ];
      description = "Power profiles of the user's own (at most 8, each with a different name).";
    };
    pinned_apps = mkOption {
      type = types.addCheck (types.listOf desktopId) (l: builtins.length l <= 64);
      default = [ ];
      description = "Desktop entry ids pinned in the Apps panel (at most 64).";
    };
    favorite_apps = mkOption {
      type = types.addCheck (types.listOf favorite) (l: builtins.length l <= 32);
      default = [ ];
      description = "Favorite applications of the user's own (at most 32).";
    };
    app_gpu = mkOption {
      type = types.addCheck (types.attrsOf pci) (a: builtins.length (lib.attrNames a) <= 128);
      default = { };
      example = { "desktop:firefox.desktop" = "0000:01:00.0"; "favorite:Blender" = "0000:01:00.0"; };
      description = "The graphics card for an application, by `desktop:<id>` or `favorite:<name>`, to its PCI address.";
    };
    session_power = {
      low_battery = nullableDoc action "What is done when the battery becomes low.";
      mains = mkOption { type = choices; default = { }; description = "Choices while on the mains."; };
      battery = mkOption { type = choices; default = { }; description = "Choices while on the battery."; };
    };
    bar_tray.overlay_percent = nullableDoc (types.ints.between 20 100) "How large the overlay of a tray icon is, in percent.";
    bar_tray.position = nullableDoc place "Where the icons of the tray are in the bar.";
    bar_indicators = {
      place = nullableDoc place "Where the indicators are.";
    } // lib.genAttrs indicators (n: nullableDoc types.bool "Whether the bar shows the ${n} indicator.");
    wallpaper = {
      kind = nullableDoc (types.enum [ "profile" "gradient" "theme" "image" ]) "What the background is: the color of the profile, a gradient, a background of ours or a picture.";
      shape = nullableDoc (types.enum [ "linear" "radial" ]) "How the gradient spreads.";
      direction = nullableDoc (types.enum [ "vertical" "horizontal" "diagonal" ]) "Where a linear gradient goes.";
      colors = nullableDoc
        (types.addCheck (types.listOf (types.enum roles)) (l: builtins.length l >= 2 && builtins.length l <= 3))
        "The two or three colors of the gradient, by the color of the profile.";
      theme = nullableDoc (types.enum [ "aurora" "horizon" "grid" "rings" "stripes" ]) "The background that sysdeck draws.";
      image = nullableDoc imagePath "The picture: the absolute path of a PNG or JPEG file.";
      fit = nullableDoc (types.enum [ "fill" "fit" "stretch" "center" "tile" ]) "How the picture is put on the screen.";
    };
    terminal.scrollback = nullableDoc (types.ints.between 100 5000) "Lines of history of each pane.";
    clipboard = {
      enabled = nullableDoc types.bool "Whether the clipboard history runs.";
      entries = nullableDoc (types.ints.between 10 200) "How many entries are kept.";
      shown = nullableDoc (types.ints.between 10 30) "How many entries the menu lists.";
      images = nullableDoc types.bool "Whether images are kept.";
      pause = nullableDoc types.bool "Whether nothing is kept for now.";
      text_limit_kib = nullableDoc (types.ints.between 1 4096) "The most a text may weigh, in KiB.";
      image_limit_mib = nullableDoc (types.ints.between 1 64) "The most an image may weigh, in MiB.";
    };
    printing.show_titles = nullableDoc types.bool "Whether a notice about a print job says the name of the document (off: a name can be private, and the screen can be shared).";
    notifications = {
      timeout = nullableDoc (types.ints.between 1 60) "Seconds a notification stays when the program does not say.";
      sticky_timeout = nullableDoc (types.ints.between 0 3600) "Seconds after which a notification that would stay until it is clicked goes anyway; 0 is never.";
    };
  };

  config = lib.mkIf cfg.enable (
    let
      # Nothing set is not written, so the program keeps its own defaults; empty tables go.
      prune = lib.filterAttrsRecursive (_: v: v != null);
      table = a: let p = prune a; in if p == { } then null else p;
      value = lib.filterAttrs (_: v: v != null) ({
        inherit (cfg) profile ascii_icons auto_power;
        folded = if cfg.folded then true else null;
        disabled = if cfg.disabled == [ ] then null else lib.sort (a: b: a < b) (lib.unique cfg.disabled);
        power_profiles = if cfg.power_profiles == [ ] then null else map prune cfg.power_profiles;
        pinned_apps = if cfg.pinned_apps == [ ] then null else lib.sort (a: b: a < b) (lib.unique cfg.pinned_apps);
        favorite_apps = if cfg.favorite_apps == [ ] then null else cfg.favorite_apps;
        app_gpu = if cfg.app_gpu == { } then null else cfg.app_gpu;
        session_power = table {
          inherit (cfg.session_power) low_battery;
          mains = table cfg.session_power.mains;
          battery = table cfg.session_power.battery;
        };
        bar_tray = table cfg.bar_tray;
        bar_indicators = table cfg.bar_indicators;
        wallpaper = table cfg.wallpaper;
        terminal = table cfg.terminal;
        clipboard = table cfg.clipboard;
        notifications = table cfg.notifications;
        printing = table cfg.printing;
      });
      generated = (pkgs.formats.toml { }).generate "sysdeck-config.toml" value;
      tui = config.programs.sysdeck;
      programIsThere = tui.enable || tui.window.enable || tui.wm.enable;
      # sysdeck reads at most 16 KiB of it and uses nothing of a larger file, and its own reader
      # (the same code as the real load) must keep every value and know every key.
      file = pkgs.runCommand "sysdeck-config.toml" { } ''
        [ "$(stat -c %s ${generated})" -le 16384 ] || { echo "config.toml is larger than the 16 KiB sysdeck reads" >&2; exit 1; }
        cp ${generated} config.toml
        ${lib.optionalString (cfg.check && programIsThere) "${tui.package}/bin/sysdeck --check-config ./config.toml"}
        cp ${generated} $out
      '';
    in
    {
      assertions = [
        {
          assertion = builtins.length (lib.unique (map (p: p.name) cfg.power_profiles)) == builtins.length cfg.power_profiles;
          message = "programs.sysdeck.settings.power_profiles: a name is used twice.";
        }
        {
          assertion = lib.all (p: p.system != null || p.usb_autosuspend != null || p.sata_link_power != null || p.charge != null) cfg.power_profiles;
          message = "programs.sysdeck.settings.power_profiles: a profile that sets nothing would do nothing.";
        }
        {
          assertion = builtins.length (lib.unique (map (a: a.name) cfg.favorite_apps)) == builtins.length cfg.favorite_apps;
          message = "programs.sysdeck.settings.favorite_apps: a name is used twice.";
        }
      ];
      environment.etc."sysdeck/config.toml".source = file;
    }
  );
}
