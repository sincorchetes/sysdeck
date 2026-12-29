{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: what NixOS installs for the kiosk is what `docs/design/kiosk.md` says, and
# the login screen cannot be pointed at a compositor that cannot show it.
#   - off, the default: no kiosk program and no measuring command is installed;
#   - on: the program and `sysdeck-kiosk-measure` are installed, and the command runs the six
#     measurements of the plan (three scenarios, each with and without `--keep-mapping`) on the card
#     it is given and saves them in a file named after the card;
#   - it refuses to run in a graphical session, where it would only fail on a card held by a compositor;
#   - `programs.sysdeck.login.compositor` is `cage` by default, and `sysdeck-kiosk` is refused with a
#     message until the kiosk can show the greeter.
#   nix-build nix/tests/kiosk-eval.nix
let
  inherit (pkgs) lib;

  # Stands for `sysdeck-kiosk`: it writes down what it was asked, so the test sees the six runs.
  fakeKiosk = pkgs.runCommand "sysdeck-kiosk-fake" { } ''
    mkdir -p $out/bin
    cat > $out/bin/sysdeck-kiosk <<'EOF'
    #!${pkgs.runtimeShell}
    echo "ran: $*"
    EOF
    chmod +x $out/bin/sysdeck-kiosk
  '';
  notBuilt = pkgs.runCommand "sysdeck-not-built" { } "mkdir -p $out/bin";

  evaluate = extra: (import (pkgs.path + "/nixos") {
    configuration = { ... }: {
      imports = [ ../module.nix extra ];
      boot.loader.grub.enable = false;
      fileSystems."/" = { device = "x"; fsType = "ext4"; };
      system.stateVersion = "25.11";
      programs.sysdeck.package = notBuilt;
      programs.sysdeck.enable = true;
    };
  }).config;

  off = evaluate { };
  on = evaluate { programs.sysdeck.kiosk = { enable = true; package = fakeKiosk; }; };

  installed = config: map (p: p.name or "") config.environment.systemPackages;
  measureOf = config: lib.findFirst (p: (p.name or "") == "sysdeck-kiosk-measure") null
    config.environment.systemPackages;

  login = extra: evaluate (lib.recursiveUpdate {
    programs.sysdeck.login = { enable = true; package = notBuilt; };
  } extra);
  failed = config: builtins.filter (a: !a.assertion) config.assertions;
  byDefault = login { };
  withKiosk = login { programs.sysdeck.login.compositor = "sysdeck-kiosk"; };

  measure = measureOf on;
  run = pkgs.runCommand "sysdeck-kiosk-measure-run" { } ''
    ${lib.optionalString (measure == null) "exit 1"}
    mkdir work && cd work
    # In a console: the six runs, in the file of the card.
    env -u WAYLAND_DISPLAY -u DISPLAY ${measure}/bin/sysdeck-kiosk-measure /dev/dri/card7 3 > screen
    saved=kiosk-card7.txt
    test "$(grep -c '^== ' $saved)" = 6
    grep -qx '== blink ' $saved
    grep -qx '== blink --keep-mapping' $saved
    grep -qx '== cursor ' $saved
    grep -qx '== full --keep-mapping' $saved
    grep -qx 'ran: --card /dev/dri/card7 --scenario full --seconds 3 --keep-mapping' $saved
    grep -qx 'ran: --card /dev/dri/card7 --scenario blink --seconds 3' $saved
    # What was shown is what was saved.
    cmp screen $saved
    # In a graphical session it says so and runs nothing.
    if WAYLAND_DISPLAY=wayland-1 ${measure}/bin/sysdeck-kiosk-measure 2> refused; then exit 1; fi
    grep -q 'run it from a console' refused
    test ! -e kiosk-card0.txt
    touch $out
  '';
in
assert lib.assertMsg (!(builtins.elem "sysdeck-kiosk-fake" (installed off)) && measureOf off == null)
  "the kiosk installs something although it is off";
assert lib.assertMsg (builtins.elem "sysdeck-kiosk-fake" (installed on) && measure != null)
  "the kiosk and its measuring command are not installed when it is on";
assert lib.assertMsg (byDefault.programs.sysdeck.login.compositor == "cage") "the compositor is not cage by default";
assert lib.assertMsg (failed byDefault == [ ]) "the login screen with cage is refused";
assert lib.assertMsg (builtins.length (failed withKiosk) == 1
  && lib.hasInfix "not possible yet" (builtins.head (failed withKiosk)).message)
  "sysdeck-kiosk is accepted as the compositor of the login screen, or refused without saying why";
pkgs.runCommand "sysdeck-kiosk-eval" { } ''
  ls ${run} > /dev/null
  touch $out
''
