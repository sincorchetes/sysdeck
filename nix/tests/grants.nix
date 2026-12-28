{ pkgs ? import <nixpkgs> { } }:

# The grants of the packaged path, for real (docs/design/security-audit.md, M13): on deb, rpm and
# Arch no service is given a file of the system when the package is installed, and root gives the
# files of one service with `sysdeck-grant enable NAME`. NixOS does not take this path (its module
# writes the tmpfiles rules of a service when its option is on, `nix/tests/services.nix`), so this
# machine is put as a package leaves one: the tool and the rules are installed by the target of
# `packaging/Makefile` that `make install` runs, two services run under their units of
# `packaging/systemd` with their users, and the module of NixOS is not there.
#
# What it shows: before the grant a write of `sysdeck-groupd` and of `sysdeck-sysctld` is refused
# with the error that has a name of its own; `enable` writes down how the file was, puts the rules
# in `/etc/tmpfiles.d` and it is `systemd-tmpfiles` that changes the file (with a program that does
# nothing in its place, nothing changes); the service then writes, with no restart; the grant is
# given again at the next boot; `disable` puts the file back as it was; a folder of tmpfiles that
# is a link is refused; and a grant that an older package gave at install is "on, from before" and
# is taken away with no record.
#   nix-build nix/tests/grants.nix
#   nix build --impure -L -f nix/tests/grants.nix
let
  lib = pkgs.lib;
  programs = pkgs.callPackage ../package.nix {
    crates = [ "sysdeck-groupd" "sysdeck-sysctld" "sysdeck-grant" ];
  };
  bin = "${programs}/bin";
  inherit (import ../service-lib.nix { inherit pkgs; }) serviceOf;

  # What a package installs of the grants: the same target of the same Makefile.
  staged = pkgs.runCommand "sysdeck-grants-staged" { nativeBuildInputs = [ pkgs.gnumake ]; } ''
    cp -r ${../../packaging} packaging
    chmod -R u+w packaging
    make -C packaging install-grants DESTDIR=$out TARGET=${bin}
  '';

  # The rules of the package that are applied at install and are about the file of sysctl.d: they
  # make it, for root alone.
  atInstall = lib.filter (line: lib.hasPrefix "f /etc/sysctl.d/" line)
    (lib.splitString "\n" (builtins.readFile ../../packaging/tmpfiles.conf));

  # `systemd-tmpfiles`, with what it was asked written down first.
  seen = pkgs.writeShellScript "seen-tmpfiles" ''
    echo "$@" >> /var/lib/tmpfiles-calls
    exec /run/current-system/sw/bin/systemd-tmpfiles "$@"
  '';

  gdbus = "${pkgs.glib}/bin/gdbus call --system";
in
pkgs.testers.runNixOSTest {
  name = "sysdeck-grants";

  nodes.machine = { ... }: lib.mkMerge [
    (serviceOf {
      unit = "sysdeck-groupd";
      bus = "org.sysdeck.Groups1";
      user = "sysdeck-group";
      description = "sysdeck service sysdeck-groupd";
      inherit bin;
    })
    (serviceOf {
      unit = "sysdeck-sysctld";
      bus = "org.sysdeck.Sysctl1";
      user = "sysdeck-sysctl";
      description = "sysdeck service sysdeck-sysctld";
      inherit bin;
    })
    {
      assertions = [{
        assertion = atInstall == [ "f /etc/sysctl.d/90-sysdeck.conf - - - -" ];
        message = "packaging/tmpfiles.conf does not make the file of sysctl.d for root alone: ${toString atInstall}";
      }];
      systemd.tmpfiles.rules = atInstall;
      security.polkit.enable = true;
      environment.systemPackages = [
        (pkgs.writeTextDir "share/polkit-1/actions/org.sysdeck.policy"
          (builtins.readFile ../../data/polkit/org.sysdeck.policy))
      ];
      virtualisation.memorySize = 1024;
    }
  ];

  testScript = ''
    create = lambda name: "${gdbus} --dest org.sysdeck.Groups1 --object-path /org/sysdeck/Groups1 --method org.sysdeck.Groups1.CreateGroup " + name + " false 2>&1"
    write = "${gdbus} --dest org.sysdeck.Sysctl1 --object-path /org/sysdeck/Sysctl1 --method org.sysdeck.Sysctl1.Write probe \"[('vm.swappiness','10')]\" false 2>&1"
    stat = lambda path: machine.succeed(f"stat -c %U:%G:%a {path}").strip()
    tool = "/usr/bin/sysdeck-grant"
    grant = tool + " --systemd-tmpfiles ${seen}"
    sysctl_file = "/etc/sysctl.d/90-sysdeck.conf"
    applied = "/etc/tmpfiles.d/sysdeck-groupd.conf"
    record_file = "/var/lib/sysdeck/grants/groupd.before"

    def refused(call, name):
        status, out = machine.execute(call)
        print(status, out)
        assert status != 0, out
        assert name in out, out

    machine.wait_for_unit("multi-user.target")

    with subtest("0. the tool and the rules are installed as a package does, where tmpfiles does not read"):
        machine.succeed("cp -r ${staged}/usr/. /usr/")
        names = machine.succeed("ls /usr/share/sysdeck/grants").split()
        assert names == ["groupd.conf", "logindd.conf", "netd.conf", "repod.conf", "selinuxd.conf", "sysctld.conf"], names
        # The folder is one of the machine and not a link, as on the distributions of the packages.
        machine.succeed("test -d /etc/tmpfiles.d && ! test -L /etc/tmpfiles.d")
        machine.fail("ls /etc/tmpfiles.d /run/tmpfiles.d /usr/lib/tmpfiles.d 2>/dev/null | grep -E '^sysdeck-(groupd|repod|netd|selinuxd|sysctld|logindd)'")
        said = machine.succeed(tool + " list")
        print(said)
        for name in ("groupd", "repod", "netd", "selinuxd", "sysctld", "logindd"):
            assert f"{name:<9} off\n" in said, said

    with subtest("1. nothing was given at install, and a write of each service is refused with the error of its name"):
        assert stat("/etc/group") == "root:root:644", stat("/etc/group")
        assert stat(sysctl_file) == "root:root:644", stat(sysctl_file)
        refused(create("team"), "org.sysdeck.Groups1.Error.NotGranted")
        refused(create("team"), "sysdeck-grant enable groupd")
        refused(write, "org.sysdeck.Sysctl1.Error.NotGranted")
        refused(write, "sysdeck-grant enable sysctld")
        machine.fail("grep -q '^team:' /etc/group")
        machine.fail(f"grep -q swappiness {sysctl_file}")
        # The units started: the file each names is there.
        machine.succeed("systemctl is-active sysdeck-groupd.service sysdeck-sysctld.service")

    with subtest("2. a folder of tmpfiles that is a link is refused, and nothing is changed"):
        machine.succeed("mkdir /run/elsewhere && ln -s /run/elsewhere /run/linked")
        status, out = machine.execute(grant + " --tmpfiles-dir /run/linked enable groupd 2>&1")
        print(status, out)
        assert status == 1 and "symbolic link" in out, out
        assert stat("/etc/group") == "root:root:644"
        machine.fail(f"test -e {record_file}")
        machine.fail("test -e /run/elsewhere/sysdeck-groupd.conf")
        # Only root gives and takes away.
        status, out = machine.execute("su nobody -s /bin/sh -c '" + tool + " enable groupd' 2>&1")
        assert status == 1 and "for root" in out, out

    with subtest("3. enable: how the file was is written down, and it is systemd-tmpfiles that gives it"):
        # With a program that does nothing in the place of systemd-tmpfiles, nothing is given.
        machine.succeed(tool + " --systemd-tmpfiles ${pkgs.coreutils}/bin/true enable groupd")
        assert stat("/etc/group") == "root:root:644", "the tool does not change the file itself"
        machine.succeed(grant + " disable groupd")

        print(machine.succeed(grant + " enable groupd"))
        assert stat("/etc/group") == "root:sysdeck-group:664", stat("/etc/group")
        calls = machine.succeed("cat /var/lib/tmpfiles-calls").strip()
        assert calls == "--create " + applied, calls
        machine.succeed(f"cmp {applied} /usr/share/sysdeck/grants/groupd.conf")
        assert stat(applied) == "root:root:644"
        record = machine.succeed(f"cat {record_file}")
        print(record)
        assert record.startswith("sysdeck-grant before 1\n") and "0 0 0644 /etc/group\n" in record, record
        assert stat(record_file) == "root:root:600"
        assert "groupd    on\n" in machine.succeed(grant + " list")

        machine.succeed(create("team"))
        machine.succeed("grep -q '^team:' /etc/group")

        # Again: the same, and what was written down first is kept.
        machine.succeed(grant + " enable groupd")
        assert machine.succeed(f"cat {record_file}") == record

    with subtest("4. the grant is given again at the next boot, by tmpfiles and nothing of ours"):
        machine.shutdown()
        machine.start()
        machine.wait_for_unit("multi-user.target")
        assert stat("/etc/group") == "root:sysdeck-group:664", stat("/etc/group")
        calls = machine.succeed("cat /var/lib/tmpfiles-calls").strip().splitlines()
        assert len(calls) == 2, f"the tool ran nothing at the boot: {calls}"
        machine.succeed(create("crowd"))
        machine.succeed("grep -q '^crowd:' /etc/group")

    with subtest("5. disable: the file is as it was, the rules and the record are gone, and the service is refused again"):
        print(machine.succeed(grant + " disable groupd"))
        assert stat("/etc/group") == "root:root:644", stat("/etc/group")
        machine.fail(f"test -e {applied}")
        machine.fail(f"test -e {record_file}")
        refused(create("crew"), "org.sysdeck.Groups1.Error.NotGranted")
        machine.succeed("grep -q '^crowd:' /etc/group")
        machine.succeed(grant + " disable groupd")
        assert "groupd    off\n" in machine.succeed(grant + " list")
        machine.succeed("systemd-tmpfiles --create --prefix=/etc/group")
        assert stat("/etc/group") == "root:root:644", "nothing gives it again"

    with subtest("6. sysctld: its file, made for root at install, is given and taken away with no restart of the service"):
        refused(write, "org.sysdeck.Sysctl1.Error.NotGranted")
        pid = machine.succeed("systemctl show -p MainPID --value sysdeck-sysctld.service").strip()
        assert pid not in ("", "0")
        print(machine.succeed(grant + " enable sysctld"))
        assert stat(sysctl_file) == "root:sysdeck-sysctl:664", stat(sysctl_file)
        assert "0 0 0644 " + sysctl_file in machine.succeed("cat /var/lib/sysdeck/grants/sysctld.before")
        machine.succeed(write)
        machine.succeed(f"grep -qx -- '-vm.swappiness = 10' {sysctl_file}")
        assert machine.succeed("systemctl show -p MainPID --value sysdeck-sysctld.service").strip() == pid
        # The rule of the package that makes the file leaves it as the grant left it.
        machine.succeed("systemd-tmpfiles --create --prefix=/etc/sysctl.d")
        assert stat(sysctl_file) == "root:sysdeck-sysctl:664", stat(sysctl_file)
        machine.succeed(grant + " disable sysctld")
        assert stat(sysctl_file) == "root:root:644", stat(sysctl_file)
        refused(write, "org.sysdeck.Sysctl1.Error.NotGranted")

    with subtest("7. a grant that an older package gave at install is on from before, and is taken away with no record"):
        machine.succeed("chgrp sysdeck-group /etc/group && chmod 0664 /etc/group")
        said = machine.succeed(grant + " list")
        print(said)
        assert "groupd    on, from before\n" in said, said
        # The upgrade took nothing away: the service still writes.
        machine.succeed(create("crew"))
        print(machine.succeed(grant + " disable groupd"))
        assert stat("/etc/group") == "root:root:644", stat("/etc/group")
        assert "groupd    off\n" in machine.succeed(grant + " list")
        machine.succeed("grep -q '^crew:' /etc/group")
  '';
}
