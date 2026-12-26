# What every package of sysdeck that is distributed carries next to its programs: the license of
# sysdeck (`LICENSE`) and the notices of the crates built into it (`THIRD-PARTY`, which
# `tools/third-party.sh` writes; `docs/design/third-party.md`). Both are in the source of the
# package (`../LICENSE` and `../THIRD-PARTY` in its `fileset`). One place, so the packages do not
# drift apart: `postInstall = (import ./notices.nix).install "sysdeck-name";`, or `... + ''` before
# a `postInstall` that already exists.
{
  install = pname: ''
    install -Dm0644 LICENSE $out/share/licenses/${pname}/LICENSE
    install -Dm0644 THIRD-PARTY $out/share/licenses/${pname}/THIRD-PARTY
  '';

  # For a package whose notices are not those of the main workspace: the compositor is a workspace
  # of its own, with its own lock file and its own `THIRD-PARTY`. Takes the file as a path.
  installFrom = pname: notices: ''
    install -Dm0644 ${../LICENSE} $out/share/licenses/${pname}/LICENSE
    install -Dm0644 ${notices} $out/share/licenses/${pname}/THIRD-PARTY
  '';
}
