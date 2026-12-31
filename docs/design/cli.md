# The command line of every program

Decided 2026-12-24 by the user: every program of sysdeck answers `-h`/`--help` and `--version`, and
what the help says is what the program takes. 40 programs read `env::args` by hand today, none with
a help, so what they accept lives only in their code.

## `sysdeck-cli`

One crate, **no dependencies** (no `clap`: every new dependency is checked, and the services with
privileges should not grow their tree for a flag), no `unsafe`, no catalogs.

- **One table per program** (`Spec`): its name, what it is for, the line of usage, its options
  (`Opt`: long name, optional short letter, the name of its value if it takes one, the help) and what
  it does with what is not an option (`Rest`). The parser, `-h` and the errors read that table, so
  the help cannot say what the program does not do.
- **`Rest`:** `Refuse` (a positional is an error), `Collect` (any number, among the options) or
  `Verbatim` (a program to run: the first positional stops the options and everything after it is
  the program's, untouched, as `sysdeck-wm PROGRAM ARG...` needs).
- **Accepted forms:** `--long VALUE`, `--long=VALUE`, `-x VALUE`, `-xVALUE`, `-x=VALUE`, grouped
  flags `-qa`, and `--` to end the options. What follows an option that takes a value is its value,
  even if it looks like an option (`--panel -h` is the panel `-h`), as the hand-written parsers did.
  A lone `-` is a positional.
- **`-h`, `--help`, `-V`, `--version`** end the reading where they are met: what comes before has
  been checked, what comes after has not. They take no value.
- **Bounds** (the arguments are untrusted): at most 256 arguments of at most 4096 bytes each,
  checked before anything is read. Never a panic: what is wrong is a `Fault`.
- **Arguments that are not text** are kept as they came when they are positionals (a path, a program),
  and refused as the value of an option.
- **Ends:** help and version go to **stdout** and end with code **0**; a wrong argument goes to
  **stderr** with code **2**, says what is wrong and `Try 'NAME --help'.`. The argument is echoed
  without control characters and cut at 64 characters, so it cannot move the cursor or change the
  title of the terminal.
- **Words:** the texts around the table (`Usage`, `Options`, the reasons of the errors) are a
  `Words` the program gives. `Words::EN` is the one of the services, which have no catalog; a
  program with a catalog (`sysdeck`; `sysdeck-window` has none, it only draws the program that runs
  in it) builds its own from `rust-i18n`, and the
  descriptions of its options with it, so `-h` follows the language like the rest of the interface.
  The crate itself loads nothing, so a service in a restricted unit starts nothing it does not need.

## Which build is this

`--version` says three things:

```
sysdeck-wm 0.1.0 (286f76c2)
sysdeck-compositor 9218070d
```

- **The number** is the one of the workspace.
- **The commit of sysdeck** comes from the build script of `sysdeck-cli`: the `SYSDECK_COMMIT` of the
  environment if there is one, else `git rev-parse --short=8 HEAD`, else `unknown`. A hash is cut to
  8 digits; anything that is not letters, digits and `-` is dropped (the variable is not trusted to
  be printable). The script runs again when `HEAD` or its log change, also in a worktree. It does
  not say whether the tree had changes: that would be stale until the script ran again.
- **The commit of the compositor** is read by the build script of `sysdeck-wm` from its own
  `Cargo.lock` (the `#` of the `source` of `sysdeck-compositor`), so it is the same in a checkout and
  in a build with no `.git`, and cannot disagree with the pin.
- The report of a crash of the window manager and `--gpu-report` start with the same line, so a
  report brought back says which build it came from.

### In NixOS

The store has no `.git`, so the packages are given the commit: `programs.sysdeck.revision`, passed to
`package.nix` and `wm-package.nix` as `SYSDECK_COMMIT`.

```nix
programs.sysdeck.revision = inputs.sysdeck.rev;   # a locked input has it; a dirty tree does not
```

Without it, `sysdeck --version` says `unknown`. To check that the laptop runs what was pushed, compare
the line of `sysdeck-wm --version` with `git log -1 --format=%h origin/main`.

## Rolling it out

1. `sysdeck-cli` and `--version` in `sysdeck` and `sysdeck-wm` (these two answer only that for now).
2. The programs of daily use take the table: `sysdeck`, `sysdeck-wm`, `sysdeck-window`,
   `sysdeck-shot`, `sysdeck-record`, `sysdeck-clipboard`. Their flags are inventoried from the code,
   and each one gets tests that what it accepted before it still accepts (`--`, order, `-x=v`).
   Done: **`sysdeck`** (`crates/sysdeck/src/cli.rs`, in the language of the user, `cli.*` in its
   catalogs). It takes nothing or one option, as before; what changed is that a wrong argument
   ends with 2 and the `Try` line (it was 1), `--version` and `-h` are met anywhere, and
   `--check-config` with no file says it needs a value. One PR per program.
   Done: **`sysdeck-wm`** (`crates/sysdeck-wm/src/cli.rs`, `Rest::Verbatim`): its options are read
   only up to the first word that is not one, so `sysdeck-wm foot -h` starts `foot -h` and
   `sysdeck-wm -- -odd --arg` starts `-odd`. What changed: an option that is not its own before the
   program is an error with code 2 (it was taken for a program), a mode (`--gpu-report`,
   `--hdr-status`, `--check`) takes no program and only one mode is given, and a file after
   `--check` that starts with a dash is given after `--`.
   Done: **`sysdeck-window`** (`crates/sysdeck-window/src/mode/cli.rs`, English words): nothing or
   one option, as before; a wrong argument ends with 2 and the `Try` line (it was 1, with a usage
   that left out `--power` and `--panel`). A test reads each mode back from the flags it starts
   `sysdeck` with.
   Done: **`sysdeck-shot`** (`crates/sysdeck-shot/src/cli.rs`, in the language of the user): `FILE`,
   `FILE --select`, `FILE --pick` and `FILE --crop X Y W H`, the shapes `sysdeck-wm` gives it; the
   file may also come after the option. The command line is read before the file is touched (it
   takes the picture away as soon as it reads it), so `-h` or a wrong argument leave it where it
   was. `OwnedWords` in `sysdeck-cli` holds the words of a program with a catalog (keys `cli.*`).
   Done: **`sysdeck-record`** (`crates/sysdeck-record/src/cli.rs`, `args.rs`): the options of the
   window manager (`--sound`, `--quality`, `--folder`, `--output`, `--window`, and `--area` with its
   four numbers after). A wrong command line ends with 2 and, since nobody looks when the window
   manager starts it, also says so in a notification, as before. A folder that is not text is now
   refused. `sysdeck-wm` builds these arguments in another workspace, with no test across.
   Done: **`sysdeck-clipboard`** (`crates/sysdeck-clipboard/src/cli.rs`, English words): one `TYPE`,
   checked as before; the command line is read before anything is taken from the input. This
   closes step 2.
3. The services (`sysdeckd`, `powerd`, `fand`, `gpud`, `entryd`, `sessiond`...). The help only
   informs: how systemd starts them does not change.
   `sysdeck_cli::plain_or_exit(name, about)` is the first line of `main` of a program that takes no
   argument: `-h` and `--version` are answered, anything else ends with 2. `crates/sysdeck-cli/
   tests/units.rs` reads the units of `packaging/` and the `ExecStart` of the Nix files and fails
   if one gives such a program an argument. Done in this batch, the services of the system bus
   that take none: `sysdeckd`, `powerd`, `gpud`, `priorityd`, `signalsd`, `sysctld`, `netd`,
   `logindd`, `selinuxd`, `repod`, `groupd`, `ufwd` (and `sysdeck-ufw-run`), `zfsd`, `backupd`.
   Second batch, the programs of the session that take none: `bar`, `lock`, `notifyd`, `polkit`,
   `greeter`, `printingd`, `printing-jobs`, `clipboard-search`, `keyring-login`, `keyring-prompt`,
   `keyring-search`, `finder-scan`, `backup-watch`, `clipboardd`. The window manager starts the bar,
   the lock screen, the notifier and the password window with no arguments (`SYSDECK_WM_*` only
   change the program), and `session-exec` runs `keyring-login` with none, so nothing changes for
   them. Third batch, the ones with arguments of their own, each with a table in a `cli.rs` and no
   change to what the units run (`tests/arguments.rs` of `sysdeck-cli` reads the units and fixes
   the arguments they give): `sysdeck-fand` (`--restore`, which the unit runs in `ExecStopPost`),
   `sysdeck-sessiond` (`--power-button`, run by the window manager), `sysdeck-keyringd` (`lock`),
   `sysdeck-entryd` (the number of the terminal, `1` in the unit) and the portal (`--try-capture
   FILE`). What changes: a word they did not know was ignored before (`fand` took `--restore`
   anywhere, `sessiond` and `keyringd` looked only at the first argument) or failed with 1 (`entryd`
   on a VT that is not a number), and now ends with 2 and the `Try` line; the file of
   `--try-capture` must be text.
   The two that run as root, `sysdeck-entry-worker` and `sysdeck-session-exec`, no unit starts: the
   supervisor starts the worker with `SEAT VT` and the worker starts `session-exec` with
   `[--keep-input] USER PROGRAM [ARG...]`. Their tables only add `-h`, `--version` and the refusal
   of an option that is not theirs, before a byte of the input is read. The worker leaves to
   `Seat::from_args` what a seat and a VT may be, and `session-exec` takes `--keep-input` only
   before the user and everything after it as the request (`Rest::Verbatim`, so `-h` after the
   program is the program's), so what each refused and accepted is the same. Tests in the worker
   feed the arguments it gives `session-exec` to the table of that program.
4. The tools of tests and backups (`probe`, `run`, `maintain`...), with a minimal help. Step 3 is
   closed by `crates/sysdeck-cli/tests/every_program.rs`: every `main.rs` and `src/bin` file of
   `crates/` calls `sysdeck_cli`, or is on its `EXEMPT` list, which is this step (15 programs at first) and
   can only shrink: the test fails when a program on it already reads its line with the table.
   First batch, the programs that serve one class on a connection of systemd (they handle the
   snapshots, so the line they take is the exact one of their units, fixed in
   `crates/sysdeck-cli/tests/arguments.rs`): `sysdeck-backup-run`, `-run-zfs` and `-run-btrfs` share
   the options and the reading of them in `run_line` of `sysdeck-backup-wire` (`CLASS [--bin-dir
   DIR] [--mount-root DIR] [--volumes FILE]`, each program with its own name and classes), and
   `sysdeck-zfs-run` takes one `CLASS`. What changes: the class may come among the options and not
   only first; `-h` and `--version` answer; a missing or wrong class of `sysdeck-zfs-run` ends with
   2, not with 1. The 7 left on the list were the other tools of the backups.
   Second batch, the probes of the VM tests (`sysdeck-backup-lvm-probe`, `sysdeck-backup-repo-probe`,
   `sysdeck-libvirt-rpc-probe`): `sysdeck_cli::minimal` reads nothing of theirs, only `-h` and
   `--version`, and gives back everything from the command word on, untouched, as text (a word that
   is not text ends with 2, where `env::args` would have panicked). An option *before* the command
   word is now refused; every test of `nix/tests` puts the command first. `sysdeck-owners-probe`
   has a table of its own (`[--client NAME] UID [NAME...]`) and still leaves what is a user and a
   name to `args::parse`; started wrong it ends with 2, not with 1, and `--client` may now be
   anywhere before the names. `sysdeck-libvirt-rpc-probe` was over the limit of lines already
   (318) and is now 6 lines longer.
   Third batch, the programs of the backups that take only `--name value` pairs and no word:
   `sysdeck-backup-capture`, `-maintain`, `-restorer` and `-schedule`, each with a table of its own
   (`Rest::Refuse`). The four options of the three of the first crate (`--repository`, `--key`,
   `--pin`, `--recovery`) are defined once in `cli` of `sysdeck-backup-capture`. The units give them
   none (`tests/arguments.rs`); the options are for a trial on a machine of its own. An argument that
   is not text ends with 2, where `env::args` panicked. The 3 left on the list are the ones with a
   word of command: `cycle`, `custody` and `guest-run`.
   Fourth batch, the three with a word of command, which closes step 4: `sysdeck-backup-cycle`
   (`[sweep] [OPTIONS]`, `Rest::Collect`: nothing or the word `sweep`, which may now come among the
   options) and `sysdeck-backup-custody` (`setup|seal|status [OPTIONS]`: one verb, none or a second
   one ends with 2) have their table in a `cli` module of their library; `sysdeck-backup-guest-run`
   puts `sysdeck-cli` in front (`-h`, `--version`, an option refused with 2) and leaves `serve`,
   `sweep` and `pin UUID` to `args.rs`, which stays the only authority on what they mean. The units
   are fixed in `tests/arguments.rs` (`@CAPTURE@` and `sweep` for `cycle`, `serve` and `sweep` for
   `guest-run`). `EXEMPT` of `every_program.rs` is empty: from now on a new program has to read its
   line with `sysdeck-cli`.
   `sysdeck-grant` (2026-12-28, `packaging.md`) was born with its table: `list | enable NAME |
   disable NAME [OPTIONS]`, the verb and the name among the options as in `sysdeck-backup-custody`,
   a name that is not one of the six grants refused with 2 and the list said, and three options
   that say where things are (`--grants`, `--tmpfiles-dir`, `--systemd-tmpfiles`), each a full
   path. Root runs it; no unit does. Its words are English only, as those of every service.
