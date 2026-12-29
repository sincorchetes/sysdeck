{ pkgs ? import <nixpkgs> { } }:

# Not a virtual machine: what NixOS installs for the kiosk is what `docs/design/kiosk.md` says, and
# the login screen cannot be pointed at a compositor that cannot show it.
#   - off, the default: no kiosk program and no measuring command is installed;
#   - on: the program and `sysdeck-kiosk-measure` are installed, and the command runs the six
#     measurements of the plan (three scenarios, each with and without `--keep-mapping`) on the card
#     it is given and saves them in a file named after the card;
#   - it refuses to run in a graphical session, where it would only fail on a card held by a compositor;
#   - `programs.sysdeck.login.compositor` is `cage` by default; `sysdeck-kiosk` is refused with a
#     message unless the window is `sysdeck-softwindow`, and then its unit has the limits of the audit.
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
  withKioskSoft = login {
    programs.sysdeck.login = { compositor = "sysdeck-kiosk"; window = "sysdeck-softwindow"; };
  };
  # The card of the kiosk, by its PCI address (the one that does not move when there are two GPUs).
  thePath = "/dev/dri/by-path/pci-0000:73:00.0-card";
  withCard = login {
    programs.sysdeck.login = { compositor = "sysdeck-kiosk"; window = "sysdeck-softwindow"; card = thePath; };
  };
  cageWithCard = login { programs.sysdeck.login.card = thePath; };
  withBadCard = login {
    programs.sysdeck.login = {
      compositor = "sysdeck-kiosk"; window = "sysdeck-softwindow";
      card = "dri/card0; rm -rf /";
    };
  };
  # The limits of the audit (F2, F3) that the unit of the greeter has, of the ones that are for the kiosk.
  limitsOf = config: lib.filterAttrs (name: _: builtins.elem name [ "LimitNOFILE" "MemoryMax" "TasksMax" ])
    config.systemd.services.sysdeck-greeter.serviceConfig;

  measure = measureOf on;
  tryOf = config: lib.findFirst (p: (p.name or "") == "sysdeck-kiosk-try") null
    config.environment.systemPackages;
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
assert lib.assertMsg (tryOf off == null && tryOf on != null)
  "the command of the first try is not installed with the kiosk, or is installed without it";
assert lib.assertMsg (!(builtins.elem "sysdeck-kiosk-fake" (installed off)) && measureOf off == null)
  "the kiosk installs something although it is off";
assert lib.assertMsg (builtins.elem "sysdeck-kiosk-fake" (installed on) && measure != null)
  "the kiosk and its measuring command are not installed when it is on";
assert lib.assertMsg (byDefault.programs.sysdeck.login.compositor == "cage") "the compositor is not cage by default";
assert lib.assertMsg (failed byDefault == [ ]) "the login screen with cage is refused";
assert lib.assertMsg (builtins.length (failed withKiosk) == 1
  && lib.hasInfix "sysdeck-softwindow" (builtins.head (failed withKiosk)).message)
  "sysdeck-kiosk is accepted with the window that needs the GPU, or refused without saying why";
assert lib.assertMsg (failed withKioskSoft == [ ]) "the kiosk with the window that draws with the processor is refused";
assert lib.assertMsg (limitsOf withKioskSoft == { LimitNOFILE = 1024; MemoryMax = "1G"; TasksMax = 64; })
  "the unit of the kiosk does not have the limits of the audit";
assert lib.assertMsg (limitsOf byDefault == { })
  "the unit of cage got limits that are for the kiosk";
assert lib.assertMsg (failed withCard == [ ]) "the kiosk with a card is refused";
assert lib.assertMsg (builtins.length (failed cageWithCard) == 1
  && lib.hasInfix "card of the kiosk" (builtins.head (failed cageWithCard)).message)
  "a card is accepted with cage, or refused without saying why";
assert lib.assertMsg (!(builtins.tryEval withBadCard.programs.sysdeck.login.card).success)
  "a card that is not a path of /dev is accepted (it goes into a script)";
pkgs.runCommand "sysdeck-kiosk-eval" { } ''
  ls ${run} > /dev/null
  # The card goes to the kiosk as it was said (with a name that has a colon in it, which a shell leaves alone),
  # and without one the kiosk gets none: it is not told card0 by the module, which would be the same as the
  # default of the program and no help.
  script=${withCard.systemd.services.sysdeck-greeter.serviceConfig.ExecStart}
  tail -n 1 $script | grep -qF 'sysdeck-kiosk --serve --card /dev/dri/by-path/pci-0000:73:00.0-card -- env -u DISPLAY'
  script=${withKioskSoft.systemd.services.sysdeck-greeter.serviceConfig.ExecStart}
  if tail -n 1 $script | grep -q -e '--card'; then echo "a card nobody said" >&2; exit 1; fi
  # The command of the first try is installed with the kiosk (building it is what shellchecks it), runs the
  # programs of this configuration, and refuses to run where it should not.
  try=${tryOf on}/bin/sysdeck-kiosk-try
  test -x $try
  grep -q 'SYSDECK_KIOSK=.*/bin/sysdeck-kiosk' $try
  grep -q 'SYSDECK_SOFTWINDOW=.*/libexec/sysdeck-login/sysdeck-softwindow' $try
  if WAYLAND_DISPLAY=wayland-1 $try 2> refused-try; then exit 1; fi
  grep -q 'text console' refused-try
  # The script starts the kiosk with the window, and not cage; with cage it is the other way round.
  script=${withKioskSoft.systemd.services.sysdeck-greeter.serviceConfig.ExecStart}
  grep -q 'sysdeck-kiosk --serve -- env -u DISPLAY .*/sysdeck-softwindow --greeter$' $script
  # (A `! grep` does not fail a build, so what must not be there is looked for with `if`.) The last line of the
  # script is what it runs when nobody said otherwise: the kiosk here, and no cage anywhere that is run.
  tail -n 1 $script | grep -q 'sysdeck-kiosk --serve'
  if grep -qE '^exec .*/bin/cage' $script; then echo "cage is run" >&2; exit 1; fi
  script=${byDefault.systemd.services.sysdeck-greeter.serviceConfig.ExecStart}
  tail -n 1 $script | grep -q '/bin/cage -s -m last -- env -u DISPLAY .*/sysdeck-window --greeter$'
  # The kiosk is there as well, for a machine where root says so (/etc/sysdeck/greeter-compositor).
  grep -qE '^    exec .*/bin/sysdeck-kiosk --serve -- .*/sysdeck-softwindow --greeter$' $script
  touch $out
''
