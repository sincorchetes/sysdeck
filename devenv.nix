{ pkgs, inputs, ... }:

let
  # Miri and cargo-fuzz only run on nightly. It is not put on PATH: the scripts that need it do.
  nightly = inputs.fenix.packages.${pkgs.stdenv.hostPlatform.system}.complete.withComponents [
    "cargo"
    "rustc"
    "miri"
    "rust-src"
  ];
in
{
  # https://devenv.sh/languages/
  languages.python.enable = true;
  languages.rust = {
    enable = true;
    components = [ "rustc" "cargo" "clippy" "rustfmt" "rust-analyzer" ];
  };

  # https://devenv.sh/packages/
  packages = with pkgs; [
    git
    util-linux # unshare: the tests of PackageKit start its daemon in a user namespace
    pkg-config
    dbus # dbus-daemon: every integration test starts its own private bus
    cargo-nextest # unit and integration tests
    cargo-mutants # mutation tests
    cargo-fuzz # fuzzing of the callback of sysdeck-pam (t-fuzz)
    cargo-llvm-cov # coverage
    cargo-audit # known vulnerabilities (RustSec) of what Cargo.lock names
    cargo-deny # licenses, advisories and sources of every dependency
    linux-pam # libpam and its headers: sysdeck-pam links against it and checks its layouts
    # What sysdeck-wm links to drive a screen by itself, found with pkg-config.
    libgbm
    libinput
    seatd # libseat
    pipewire # libpipewire: the crate of the portal (sysdeck-portal) links against it
    udev
    libxkbcommon # found with pkg-config by the build of smithay-client-toolkit (sysdeck-lock)
  ];

  # The tests of the Updates and Packages panels also run against the real PackageKit daemon with
  # its `dummy` backend (it lists made-up packages and changes nothing). It is not on PATH
  # (it is a libexec binary), so the tests find it through this variable. The daemon writes its
  # database under its own prefix, so the tests start it in a user namespace of their own.
  env.SYSDECK_PACKAGEKITD = "${pkgs.packagekit}/libexec/packagekitd";

  # rustables (the nftables netlink reader in sysdeckd) generates its bindings
  # with bindgen at build time, which needs libclang and the C headers.
  env.LIBCLANG_PATH = "${pkgs.libclang.lib}/lib";
  env.BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.linuxHeaders}/include -isystem ${pkgs.glibc.dev}/include";

  # sysdeck-window loads most of these when it runs; nothing links against them. libpam is the
  # exception to the comment: sysdeck-pam links against it (see LIBRARY_PATH below), and the
  # binary of a test has to find it again when it runs.
  env.LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
    vulkan-loader
    libGL
    wayland
    libxkbcommon
    libx11
    libxcursor
    libxi
    linux-pam
    libgbm
    libinput
    seatd
    udev
  ]);

  # The linker that cargo uses here is the one of devenv (clang with lld), not the wrapper of nix,
  # so it does not add the folders of the packages by itself: `-lpam` of sysdeck-pam is found
  # through this.
  # `-lxkbcommon` of sysdeck-wm is found the same way.
  env.LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.linux-pam pkgs.libxkbcommon pkgs.libgbm pkgs.libinput pkgs.seatd pkgs.udev ];

  # https://devenv.sh/scripts/
  scripts.t-unit.exec = "cargo nextest run --workspace --lib \"$@\"";
  scripts.t-int.exec = "cargo nextest run --workspace --tests \"$@\"";
  scripts.t-mut.exec = "cargo mutants \"$@\"";
  # What of sysdeck-pam does not call libpam or `cc`, which Miri cannot run.
  scripts.t-miri.exec = ''
    PATH=${nightly}/bin:$PATH cargo miri test -p sysdeck-pam --lib -- --skip login:: --skip layout_tests "$@"
  '';
  scripts.t-fuzz.exec = ''
    cd "$DEVENV_ROOT/crates/sysdeck-pam" && PATH=${nightly}/bin:$PATH cargo fuzz run converse "$@"
  '';
  scripts.t-types.exec = "cargo clippy --workspace --all-targets -- -D warnings";
  scripts.t-audit.exec = "cargo audit \"$@\"";
  scripts.t-deny.exec = "cargo deny check \"$@\"";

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
    cargo audit --version
    cargo deny --version
  '';
}
