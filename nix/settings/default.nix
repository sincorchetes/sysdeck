{ ... }:

# The files that configure sysdeck itself, rendered from options: `config.toml` and the three
# files of the window manager. See `docs/design/nixos-module-audit.md` (section 4) for why they go
# to `/etc/sysdeck/` and are not written into a home.
{
  imports = [
    ./config-toml.nix
    ./wm-conf.nix
  ];
}
