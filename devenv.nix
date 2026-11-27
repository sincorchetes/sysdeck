{ pkgs, ... }:

{
  # https://devenv.sh/languages/
  languages.rust = {
    enable = true;
    components = [ "rustc" "cargo" "clippy" "rustfmt" "rust-analyzer" ];
  };

  # https://devenv.sh/packages/
  packages = with pkgs; [
    git
    pkg-config
    dbus # dbus-daemon: every integration test starts its own private bus
    cargo-nextest # unit and integration tests
    cargo-mutants # mutation tests
    cargo-llvm-cov # coverage
  ];

  # https://devenv.sh/scripts/
  scripts.t-unit.exec = "cargo nextest run --workspace --lib \"$@\"";
  scripts.t-int.exec = "cargo nextest run --workspace --tests \"$@\"";
  scripts.t-mut.exec = "cargo mutants \"$@\"";
  scripts.t-types.exec = "cargo clippy --workspace --all-targets -- -D warnings";

  # https://devenv.sh/git-hooks/
  git-hooks.hooks = {
    rustfmt.enable = true;
    clippy.enable = true;
  };

  enterShell = ''
    echo "sysdeck dev shell — rustc $(rustc --version | cut -d' ' -f2)"
  '';

  # https://devenv.sh/tests/
  enterTest = ''
    cargo --version
    cargo nextest --version
    cargo mutants --version
  '';
}
