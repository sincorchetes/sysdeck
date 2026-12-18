{ config, lib, ... }:

# Which panels of the dashboard are compiled in. Each is a cargo feature of `crates/sysdeck`
# (docs/design/panels.md), so a panel left out is not built, not installed and not linked.
let
  tui = config.programs.sysdeck;
  components = import ./components.nix { inherit config lib; };
in
{
  options.programs.sysdeck.modules = lib.genAttrs components.allPanels (name: lib.mkOption {
    type = lib.types.bool;
    default = true;
    description = ''
      Whether the `${name}` panel is compiled into the `sysdeck` command. Turning it off builds
      the dashboard without it (`--no-default-features` with the other panels as features).
      This is not the runtime list of the Settings panel (`disabled` in `config.toml`), which
      only hides a panel that is there.
    '';
  });

  config.assertions = [{
    assertion = components.panelsOn != [ ];
    message = "programs.sysdeck.modules: at least one panel has to stay on.";
  }];
}
