# packaging/vmtest: the packages in a real distribution, under its policy

The tests of `nix/tests` run on NixOS, which has no AppArmor and no SELinux turned on. What the
package does on Debian and on AlmaLinux, with the profiles in enforce and the domains enforcing, is
tried here: the packages are built from the tree, installed in a machine of that distribution, and
a check runs in it. Each check has a machine of its own, which is thrown away afterwards.

It is what `docs/design/security-audit.md` asks for in H6, and how M11, M13, M21, L1 and the `/run`
of the strict units were measured.

## What it needs

- `docker`, and `/dev/kvm` that the user may open.
- For AlmaLinux, `cargo` and `git` on the host (`packaging/rpm/make-sources.sh`), and the change
  committed: the RPM is built from what `git archive` gives.
- The cloud images, once: `packaging/vmtest/fetch-images.sh` (about 900 MB for the two).
- About 6 GB of memory free for a machine, and the network: the machines install packages of
  their distribution (ZFS among them).

**It does not run in the pipeline.** It needs KVM, it takes minutes for each check and it fetches
from the mirrors of two distributions. It is run by hand, before a change to a unit, a profile, a
module of SELinux or a script of a package is merged. Whether it runs in CI, and where, is decided
with the pipeline.

## Run it

    packaging/vmtest/fetch-images.sh                 # once
    packaging/vmtest/run.sh debian                   # builds the .deb and runs every check
    packaging/vmtest/run.sh almalinux
    packaging/vmtest/run.sh debian zfs               # one check
    packaging/vmtest/run.sh debian --packages target/vmtest/packages-debian services

It prints each `PASS:` and `FAIL:` and ends with 0 if every check passed. The whole of what a check
printed is in `target/vmtest/out/DISTRO-CHECK.log`, and the serial console of the machine next to
it. One run at a time: two machines at once want more memory than most desks have.

## The checks

| Check | Where | What it looks at |
| --- | --- | --- |
| `services` | both | Every service of the system bus starts, confined, with nothing refused; no grant is on after the install; a strict unit cannot write in `/run` |
| `zfs` | both | With a real ZFS: every kind of request of `sysdeck-zfsd` and of the two ZFS classes of the backups; on Debian, what their profiles must refuse |
| `selinuxd` | AlmaLinux | `sysdeck-selinuxd` does nothing until it is given its files, and then switches the mode and a boolean with no capability |
| `backups-mount` | Debian | The profiles of the LVM and Btrfs classes of the backups let each mount what it asks, and nothing else |
| `polkit` | both | With the polkit of the distribution, a question of `sysdeck-signalsd` and of `sysdeck-priorityd` about another user carries its details, the rules see them and the agent shows the message filled in (M4) |
| `libvirt` | both | With libvirt as shipped, the user of the unit that freezes guests cannot define a machine and the unit serves nothing; with the two steps of `packaging/README.md` done, it serves, and that user still cannot define one (H4) |
| `login` | both | The login packages: the kiosk shows the greeter on the screen of the machine (a virtio GPU), the supervisor, the kiosk and its window in their domains or profile; typed on a keyboard of `uinput` (`checks/type.py`), a wrong password and root are refused and the right password opens a session as the user, with her groups, on seat0 and tty1; closing it brings the screen back, and the policy refused nothing |

A check is a `bash` script of `checks/` that sources `lib.sh`, says `PASS:` or `FAIL:` for each
thing and ends with `summary`. To look inside a machine there is no shell to attach to: write a
check that prints what you want to see.

## What is in the folder

- `run.sh`: the entry point, on the host.
- `fetch-images.sh`: the cloud images, checked against the checksums of their distributions.
- `Dockerfile`: the container that the machines boot in (QEMU, cloud-init seed, ssh); nothing of
  sysdeck is in it.
- `boot.sh`: inside that container, boots one machine, runs one check in it and powers it off.
- `build-rpm.sh`: inside an `almalinux:10` container, builds the RPMs.
- `checks/`: the checks and what they share.

## What it does not do

- The whole run of the system backups (custody of the key, a copy, a restore) is not a check yet.
- The services that write a file of the system (`groupd`, `netd`, `repod`, `sysctld`, `logindd`,
  `ufwd`) are started and seen confined, but no call of theirs is made.
- Ubuntu, whose kernel mediates the bus, and Arch are not tried.
- The disks of the machines are files: a pool on a real disk is not tried.
