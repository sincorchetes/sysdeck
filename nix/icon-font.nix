{ lib, stdenvNoCC }:

# The font of the icons the modules draw (see `tools/icon-font`): ours, under the SIL OFL, so
# nothing of another project's licenses comes with it.
stdenvNoCC.mkDerivation {
  pname = "sysdeck-icons";
  version = "1.0";

  src = lib.fileset.toSource {
    root = ../data/fonts;
    fileset = ../data/fonts;
  };

  installPhase = ''
    install -Dm0644 -t $out/share/fonts/truetype sysdeck-icons.ttf
    install -Dm0644 -t $out/share/doc/sysdeck-icons OFL.txt
  '';

  meta = {
    description = "The icons of sysdeck, as a font";
    license = lib.licenses.ofl;
    platforms = lib.platforms.all;
  };
}
