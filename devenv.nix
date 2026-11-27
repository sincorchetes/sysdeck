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
    dbus # dbus-run-session: bus privado para tests de integración
    cargo-nextest # tests unitarios e integración
    cargo-mutants # tests de mutación
    cargo-llvm-cov # cobertura
  ];

  # https://devenv.sh/scripts/
  scripts.t-unit.exec = "cargo nextest run --lib";
  scripts.t-int.exec = "dbus-run-session -- cargo nextest run --tests";
  scripts.t-mut.exec = "cargo mutants";
  scripts.t-types.exec = "cargo clippy --all-targets -- -D warnings";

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
