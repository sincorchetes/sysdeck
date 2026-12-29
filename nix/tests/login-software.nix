{ pkgs }:

# The whole cycle of `login.nix` (the greeter, PAM, the session, the screen coming back, the
# sandbox of the greeter) with the greeter drawn by `sysdeck-softwindow`, with the CPU and `wl_shm`,
# inside `cage`. It also reads the screen, so that what is shown is text and not only a process that
# runs. Run it with:
#   nix build --impure --no-link --expr 'import ./nix/tests/login-software.nix { pkgs = import <nixpkgs> { }; }'
import ./login.nix {
  inherit pkgs;
  window = "sysdeck-softwindow";
}
