# The disk of `nvidia-guest.nix`. Build it with:
#   nix-build nix/vm/nvidia-image.nix -o /tmp/nvidia-guest
{ pkgs ? import <nixpkgs> { } }:

let
  system = import <nixpkgs/nixos> { configuration = ./nvidia-guest.nix; };
in
import <nixpkgs/nixos/lib/make-disk-image.nix> {
  inherit pkgs;
  inherit (pkgs) lib;
  config = system.config;
  format = "qcow2";
  partitionTableType = "efi";
  label = "nixos";
  diskSize = "auto";
  additionalSpace = "4G";
}
