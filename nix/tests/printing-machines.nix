{ pkgs ? import <nixpkgs> { } }:

# Boots NixOS with `programs.sysdeck.printing` and `programs.sysdeck.machines` on, and the settings
# of sysdeck rendered, and looks at what they were meant to give: CUPS and its socket, the
# `cups-pk-helper` service on the system bus and its polkit actions, libvirt and `libvirt-dbus`
# with the actions of libvirt, and the files of `/etc/sysdeck`. No program of sysdeck is needed, so
# nothing is built from the workspace.
#   nix-build nix/tests/printing-machines.nix
pkgs.testers.runNixOSTest {
  name = "sysdeck-printing-machines";

  nodes.machine = { ... }: {
    imports = [ ../module.nix ];
    programs.sysdeck = {
      printing.enable = true;
      machines.enable = true;
      settings = {
        enable = true;
        clipboard.entries = 100;
        wm.policy.screenCapture = false;
      };
    };
    environment.systemPackages = [ pkgs.qpdf pkgs.poppler-utils ];
    virtualisation.memorySize = 1536;
  };

  testScript = ''
    machine.wait_for_unit("multi-user.target")

    with subtest("CUPS is there and listens on its socket"):
        machine.wait_for_unit("cups.service")
        machine.succeed("test -S /run/cups/cups.sock")

    with subtest("Avahi finds the printers of the network"):
        machine.wait_for_unit("avahi-daemon.service")
        # The panel asks avahi over the system bus: the name must be there to be asked.
        machine.succeed("busctl --system list | grep -q org.freedesktop.Avahi")

    with subtest("the generated test page is a PDF that real tools accept"):
        # The file is the one the writer of `sysdeck-printing` makes (a Rust test keeps it equal).
        machine.copy_from_host("${./fixtures/test-page.pdf}", "/root/test-page.pdf")
        machine.succeed("qpdf --check /root/test-page.pdf")
        machine.succeed("pdftotext /root/test-page.pdf - | grep -q vm-printer")
        # cupsd turns it into what a driver needs, through pdftops, the filter that feeds drivers wanting PostScript.
        machine.copy_from_host("${./fixtures/generic.ppd}", "/root/generic.ppd")
        machine.succeed("cupsfilter -p /root/generic.ppd -m application/vnd.cups-postscript /root/test-page.pdf > /root/page.ps")
        machine.succeed("head -c 4 /root/page.ps | grep -q '%!PS'")

    with subtest("cups-pk-helper is on the bus and asks polkit"):
        machine.succeed("busctl --system list --activatable > /tmp/activatable")
        machine.succeed("grep -q org.opensuse.CupsPkHelper.Mechanism /tmp/activatable")
        machine.succeed("pkaction > /tmp/actions")
        machine.succeed("grep -q org.opensuse.cupspkhelper.mechanism.printeraddremove /tmp/actions")

    with subtest("libvirt and libvirt-dbus"):
        machine.wait_for_unit("libvirtd.service")
        machine.succeed("busctl --system list --activatable > /tmp/activatable")
        machine.succeed("grep -q '^org.libvirt ' /tmp/activatable")
        machine.succeed("grep -q org.libvirt.api.domain.start /tmp/actions")
        machine.succeed("systemctl cat libvirt-dbus.service")
        # Called as root (the policy lets root), the service starts on demand and answers.
        machine.succeed("busctl --system introspect org.libvirt /org/libvirt/QemuConnect")

    with subtest("the settings are rendered, and the policy is a plain file of root"):
        machine.succeed("grep -qx 'entries = 100' /etc/sysdeck/config.toml")
        machine.succeed("test -f /etc/sysdeck/wm-policy.conf && ! test -L /etc/sysdeck/wm-policy.conf")
        machine.succeed("grep -qx 'screen-capture off' /etc/sysdeck/wm-policy.conf")
        machine.succeed("test \"$(stat -c %U:%a /etc/sysdeck/wm-policy.conf)\" = root:644")
  '';
}
