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

    with subtest("the methods the panel calls are the ones the helper has, with these signatures"):
        machine.succeed("busctl --system introspect org.opensuse.CupsPkHelper.Mechanism / > /tmp/mechanism")
        for method, arguments in [
            ("PrinterAdd", "sssss"),
            ("PrinterAddWithPpdFile", "sssss"),
            ("PrinterDelete", "s"),
            ("PrinterSetDefault", "s"),
            ("PrinterSetEnabled", "sb"),
            ("PrinterSetAcceptJobs", "sbs"),
        ]:
            machine.succeed(f"grep -Eq '^\\.{method}[[:space:]]+method[[:space:]]+{arguments}[[:space:]]+s[[:space:]]' /tmp/mechanism")

    with subtest("add, make default, pause, stop accepting and remove a queue through the helper, as root"):
        helper = "busctl --system call org.opensuse.CupsPkHelper.Mechanism / org.opensuse.CupsPkHelper.Mechanism"
        # An installed PPD of CUPS itself and a socket that nobody listens on: the queue only has to exist.
        machine.succeed(f"{helper} PrinterAdd sssss vm-queue socket://127.0.0.1:9100 drv:///sample.drv/generic.ppd \"\" \"\" | grep -qx 's \"\"'")
        machine.succeed("lpstat -p vm-queue")
        machine.succeed(f"{helper} PrinterSetDefault s vm-queue | grep -qx 's \"\"'")
        machine.succeed("lpstat -d | grep -q vm-queue")
        machine.succeed(f"{helper} PrinterSetEnabled sb vm-queue false | grep -qx 's \"\"'")
        machine.succeed("lpstat -p vm-queue | grep -qi disabled")
        machine.succeed(f"{helper} PrinterSetAcceptJobs sbs vm-queue false \"\" | grep -qx 's \"\"'")
        machine.succeed("lpstat -a vm-queue | grep -qi 'not accepting'")
        machine.succeed(f"{helper} PrinterDelete s vm-queue | grep -qx 's \"\"'")
        machine.fail("lpstat -p vm-queue")

    with subtest("the helper takes everywhere as the PPD of a driverless queue"):
        helper = "busctl --system call org.opensuse.CupsPkHelper.Mechanism / org.opensuse.CupsPkHelper.Mechanism"
        # A shared queue of this same cupsd is the IPP printer that is asked what it can print.
        machine.succeed(f"{helper} PrinterAdd sssss vm-source socket://127.0.0.1:9100 drv:///sample.drv/generic.ppd \"\" \"\" | grep -qx 's \"\"'")
        machine.succeed("lpadmin -p vm-source -o printer-is-shared=true")
        # The helper answers with an empty text of error, and cupsd makes the queue with the URI
        # it was given (it is paused until the source printer answers: what matters is the add).
        machine.succeed(f"{helper} PrinterAdd sssss vm-every ipp://localhost/printers/vm-source everywhere \"\" \"\" | grep -qx 's \"\"'")
        machine.succeed("lpstat -v vm-every | grep -q ipp://localhost/printers/vm-source")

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
