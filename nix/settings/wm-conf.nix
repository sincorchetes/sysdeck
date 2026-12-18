{ config, lib, pkgs, ... }:

# `wm.conf`, `wm-rules.conf` and `wm-policy.conf` of `sysdeck-wm` (docs/design/compositor.md), as
# typed options. The first two are the user's own file in `~/.config/sysdeck/`: they are rendered
# to `/etc/sysdeck/` for the user to link, like `config.toml`. The policy is the administrator's, read
# from `/etc/sysdeck/wm-policy.conf` itself, as a plain file of root. When the window manager is
# installed, each file is checked at build time by `sysdeck-wm --check`, the program's own parser.
let
  inherit (lib) mkOption types;
  cfg = config.programs.sysdeck.settings;
  wm = config.programs.sysdeck.wm;

  # A word of a line of those files: bare if it is plain, else in double quotes.
  word = w:
    if builtins.match "[A-Za-z0-9_./:+=@%*-]+" w != null then w
    else "\"" + lib.replaceStrings [ "\\" "\"" ] [ "\\\\" "\\\"" ] w + "\"";
  line = words: lib.concatStringsSep " " (map word words);

  actions = [
    "focus" "move" "resize" "split" "layout" "workspace" "move-to-workspace" "float" "fullscreen"
    "focus-mode" "close" "terminal" "launcher" "clipboard" "session" "lock" "project" "scratchpad"
    "move-to-scratchpad" "resize-mode" "screenshot" "quit" "next-layout" "exec"
  ];
  onOff = b: if b then "on" else "off";
  nullable = type: description: mkOption { inherit description; type = types.nullOr type; default = null; };

  pointer = types.submodule { options = {
    tap = nullable types.bool "Tap to click.";
    natural-scroll = nullable types.bool "Natural scrolling.";
    disable-while-typing = nullable types.bool "Disable while typing.";
    middle-emulation = nullable types.bool "Middle button emulation.";
    left-handed = nullable types.bool "Left-handed buttons.";
    accel-profile = nullable (types.enum [ "flat" "adaptive" ]) "The acceleration profile.";
    accel-speed = nullable (types.addCheck types.float (x: x >= -1.0 && x <= 1.0)) "Acceleration speed, -1 to 1.";
    click-method = nullable (types.enum [ "areas" "fingers" ]) "The click method.";
    scroll-method = nullable (types.enum [ "two-finger" "edge" "button" "off" ]) "The scroll method.";
  }; };

  # The file takes at most three decimals: `0.5` is `0.500`.
  speed = x:
    let
      milli = builtins.floor (lib.max x (-x) * 1000 + 0.5);
      frac = toString (milli - milli / 1000 * 1000);
    in
    (if x < 0 && milli != 0 then "-" else "") + toString (milli / 1000) + "."
    + lib.fixedWidthString 3 "0" frac;
  value = v:
    if lib.isBool v then onOff v else if lib.isFloat v then speed v else toString v;

  pointerLines = device: p: lib.concatLists (lib.mapAttrsToList
    (key: v: lib.optional (v != null) (line [ device key (value v) ]))
    (lib.filterAttrs (n: _: n != "_module") p));

  kb = cfg.wm.keyboard;
  wmConf = lib.concatStringsSep "\n" (lib.filter (s: s != "") (
    map (c: "unbind ${word c}") cfg.wm.unbind
    ++ lib.mapAttrsToList (combo: words: "bind ${word combo} ${line words}") cfg.wm.bind
    ++ lib.optional (kb.layout != null) "keyboard layout ${kb.layout}"
    ++ lib.optional (kb.variant != null) "keyboard variant ${kb.variant}"
    ++ lib.optional (kb.options != null) "keyboard options ${kb.options}"
    ++ lib.optional (kb.repeat != null) "keyboard repeat ${toString kb.repeat.rate} ${toString kb.repeat.delay}"
    ++ pointerLines "touchpad" cfg.wm.touchpad
    ++ pointerLines "mouse" cfg.wm.mouse
    ++ lib.optional (cfg.wm.focusFollowsMouse != null) "focus-follows-mouse ${onOff cfg.wm.focusFollowsMouse}"
    ++ lib.optional (cfg.wm.primarySelection != null) "primary-selection ${onOff cfg.wm.primarySelection}"
    ++ lib.mapAttrsToList (n: screen: "workspace ${n} output ${screen}") cfg.wm.workspaceOutputs
    ++ map (argv: "exec ${line argv}") cfg.wm.exec
    ++ [ cfg.wm.extraConfig ]
  )) + "\n";

  ruleLine = r: lib.concatStringsSep " " (
    lib.optional (r.app != null) "app=${word r.app}"
    ++ lib.optional (r.title != null) "title=${word r.title}"
    ++ r.actions
    ++ lib.optional (r.workspace != null) "workspace ${toString r.workspace}"
  );
  rulesConf = lib.concatMapStringsSep "\n" ruleLine cfg.wm.rules
    + lib.optionalString (cfg.wm.extraRules != "") ("\n" + cfg.wm.extraRules) + "\n";

  policy = cfg.wm.policy;
  policyConf = lib.concatStrings (
    lib.optional (!policy.clipboardManagers) "clipboard-managers off\n"
    ++ lib.optional (!policy.screenCapture) "screen-capture off\n"
    ++ lib.optional (!policy.userPrograms) "user-programs off\n");

  # Checked by the program itself, when the window manager is part of this configuration.
  checked = name: text:
    let file = pkgs.writeText name text; in
    if wm.enable then
      pkgs.runCommand "sysdeck-${name}-checked" { } ''
        cp ${file} ${name}
        ${wm.package}/bin/sysdeck-wm --check ./${name}
        cp ${file} $out
      ''
    else file;

  wmConfUsed = cfg.wm.bind != { } || cfg.wm.unbind != [ ] || cfg.wm.exec != [ ] || cfg.wm.extraConfig != ""
    || lib.any (v: v != null) [ kb.layout kb.variant kb.options kb.repeat cfg.wm.focusFollowsMouse cfg.wm.primarySelection ]
    || cfg.wm.workspaceOutputs != { }
    || lib.any (p: lib.any (v: v != null) (lib.attrValues (lib.filterAttrs (n: _: n != "_module") p))) [ cfg.wm.touchpad cfg.wm.mouse ];
in
{
  options.programs.sysdeck.settings.wm = {
    bind = mkOption {
      type = types.addCheck (types.attrsOf (types.listOf types.str)) (b: builtins.length (lib.attrNames b) <= 256);
      default = { };
      example = { "mod+Return" = [ "terminal" ]; "super+v" = [ "clipboard" ]; "mod+p" = [ "exec" "sysdeck-keyring-search" ]; };
      description = "`bind COMBO ACTION [ARGUMENTS]`: the action is one of the closed list of the window manager, or `exec` and a program.";
    };
    unbind = mkOption { type = types.listOf types.str; default = [ ]; example = [ "mod+c" ]; description = "Default shortcuts turned off (`unbind COMBO`)."; };
    keyboard = {
      layout = nullable types.str "Layouts of xkb, such as `us,es`.";
      variant = nullable types.str "Variants of xkb.";
      options = nullable types.str "Options of xkb, such as `grp:alt_shift_toggle`.";
      repeat = nullable (types.submodule { options = {
        rate = mkOption { type = types.ints.between 1 100; default = 30; description = "Keys a second."; };
        delay = mkOption { type = types.ints.between 100 2000; default = 400; description = "Milliseconds before repeating."; };
      }; }) "Repeat of the keys.";
    };
    touchpad = mkOption { type = pointer; default = { }; description = "Settings of the touchpads (only on the bare screen)."; };
    mouse = mkOption { type = pointer; default = { }; description = "Settings of the mice (only on the bare screen)."; };
    focusFollowsMouse = nullable types.bool "Whether the focus goes to the window the pointer moves onto, with no click (`focus-follows-mouse`).";
    primarySelection = nullable types.bool "Whether what is selected is offered to the middle button; `false` refuses it (`primary-selection`).";
    workspaceOutputs = mkOption {
      type = types.addCheck
        (types.attrsOf (types.strMatching "[A-Za-z0-9._:-]{1,32}"))
        (w: lib.all (n: builtins.match "([1-9]|10)" n != null) (lib.attrNames w));
      default = { };
      example = { "3" = "DP-1"; "4" = "HDMI-A-1"; };
      description = "The screen a workspace (1 to 10) is shown on, by the name of its connector (`workspace N output NAME`).";
    };
    exec = mkOption {
      type = types.listOf (types.listOf types.str);
      default = [ ];
      example = [ [ "sysdeck-window" "--terminal" ] ];
      description = "Programs started with the session (`exec PROGRAM ARGUMENTS...`), each as a list of words.";
    };
    extraConfig = mkOption { type = types.lines; default = ""; description = "Lines added to `wm.conf` as they are."; };

    rules = mkOption {
      type = types.addCheck (types.listOf (types.submodule { options = {
        app = nullable types.str "The name the program gives itself; `*` is any run of characters.";
        title = nullable types.str "Text of the title; `*` is any run of characters.";
        actions = mkOption { type = types.listOf (types.enum [ "float" "tile" "fullscreen" "tearing" ]); default = [ ]; description = "What is done to the window."; };
        workspace = nullable (types.ints.between 1 10) "The workspace the window goes to.";
      }; })) (r: builtins.length r <= 256);
      default = [ ];
      example = [ { app = "steam_app_*"; actions = [ "tearing" "fullscreen" ]; } ];
      description = "Rules of `wm-rules.conf` (at most 256).";
    };
    extraRules = mkOption { type = types.lines; default = ""; description = "Lines added to `wm-rules.conf` as they are."; };

    policy = {
      clipboardManagers = mkOption { type = types.bool; default = true; description = "Whether the clipboard without a window (`data-control`) is given to the programs of the session."; };
      screenCapture = mkOption { type = types.bool; default = true; description = "Whether `ext-image-copy-capture` is given to anyone: screenshots, recording and sharing."; };
      userPrograms = mkOption { type = types.bool; default = true; description = "Whether `exec` of `wm.conf` starts anything."; };
    };
  };

  config = lib.mkMerge [
    (lib.mkIf (cfg.enable && wmConfUsed) {
      assertions = [{
        assertion = lib.all (w: lib.elem (lib.head (w ++ [ "" ])) actions) (lib.attrValues cfg.wm.bind);
        message = "programs.sysdeck.settings.wm.bind: the action is one of ${lib.concatStringsSep ", " actions}.";
      }];
      environment.etc."sysdeck/wm.conf".source = checked "wm.conf" wmConf;
    })
    (lib.mkIf (cfg.enable && (cfg.wm.rules != [ ] || cfg.wm.extraRules != "")) {
      environment.etc."sysdeck/wm-rules.conf".source = checked "wm-rules.conf" rulesConf;
    })
    # The policy counts only as a plain file of root that nobody else can write: a copy, not a link.
    (lib.mkIf (policyConf != "") {
      environment.etc."sysdeck/wm-policy.conf" = {
        source = checked "wm-policy.conf" policyConf;
        mode = "0644";
      };
    })
  ];
}
