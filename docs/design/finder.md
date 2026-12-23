# Finder

Decision record for the Finder module: a panel to find files by name, over an index that a small program of the user builds in the background. **Status: decided with the user 2026-12-23; steps 1 (this record), 2 (the format of the index), 3 (the walk), 4 (the search), 5 (the program, its units and the NixOS option) 6 (the panel) and 7 (show in Files) are built.** The rules in `AGENTS.md` still apply.

## What it is, and what it is not

- **It finds files by name and path, in the home of the user.** It does not read the content of files, it does not look outside `$HOME`, and it does not see what the user cannot list. A search of content stays a walk that is bounded and can be cancelled, and is not part of this.
- **It never acts on a file.** It lists, copies a path and (step 7) shows it in the Files panel. Deleting, moving or opening is the Files panel's, with its own checks (`files.md`).
- **No system-wide index and no `fanotify`** (decided): both need a privilege (`CAP_SYS_ADMIN` or root) for a convenience, and a machine-wide index that is filtered by who asks is the model of `plocate`, with a setgid binary. If it is ever wanted, it is a decision and a service of its own, like `sysdeck-zfsd`.
- **No `inotify`** (decided): one watch for each directory, a limit (`fs.inotify.max_user_watches`) that a home can pass, lost events when the queue overflows, and a race between making a directory and watching it. A periodic walk has none of that, and the cost is that a new file waits for the next pass or for "scan now".

## Parts

Three crates, each with one reason to change, and **no new dependency** (`std` only: no `walkdir`, no `fst`, no `memmap2`, no `rustix`):

1. **`sysdeck-finder-index`** (library, no D-Bus, no graphics): the format of the index with its reader and writer, the walk of a tree behind a trait `Filesystem` (so that it is tried with one in memory), the exclusions, and the search.
2. **`sysdeck-finder-scan`** (a program that makes one pass and ends): run by a timer of the user manager, reads `$HOME`, writes the index. It has no bus name and no socket.
3. **`sysdeck-finder`** (the panel of the TUI): a box to type, the list of results, the state of the index, copying a path, and "scan now".

The index is a file, so the panel and the program share nothing else: no service to be asked, no protocol, and a panel that is closed costs nothing.

## The index

- **Where:** `$XDG_STATE_HOME/sysdeck/finder/index` (`~/.local/state` by default), in a folder of mode `0700`, the file `0600`. Only the user can read what the user could list: there is no filtering at query time because there is nothing to filter.
- **Written whole and renamed over the old one**, so a reader never sees half an index, as the files of `sysdeck-monitors` are.
- **Format v1** (binary, little endian, built): a header of 28 bytes (the magic `SDFINDIX`, the version, flags with one bit for a pass that was cut short, the time of the pass, how many directories and names the pass could not take, and how many entries follow) and then, for each entry, its kind (file, directory, other), the length of its path in two bytes, and the path, relative to `$HOME`. The path is text, has no NUL, no `/` at the start or the end, no empty part and no `.` or `..` (so that joining it to the home cannot leave it); it is checked when it is written and again when it is read.
- **Bounds, checked before anything is allocated:** 2 000 000 entries, 4096 bytes for a path, 256 MiB for the file. A file that is longer, with a count that does not fit, a length that passes the end, a path that is not text of the filesystem or a version that is not known is an **error**, never a panic and never a partial answer (`AGENTS.md`: everything that comes from outside is untrusted, and the index is outside the process that reads it).
- **A pass that reaches a bound writes what it has and says so** (`partial`), and the panel shows it.

## The walk

- From `$HOME`, **without following symbolic links** (no loops, and nothing from outside `$HOME` comes in), and **staying on the filesystem of `$HOME`** (the device does not change), so that mounts, network filesystems and `/proc`-like trees are not entered.
- **Excluded by default** (a fixed list in the first version): `.cache`, `target`, `node_modules`, `.git/objects`, `.cargo/registry`, `.rustup`, `.npm`, `.local/share/Trash`, and a directory that is the root of another filesystem (a btrfs subvolume, a snapshot). A list the user can edit (`[finder]` in `config.toml`, which needs `sysdeck-core` and its validation) is a later step, after the cost of a real pass is measured.
- A directory that cannot be read is skipped and counted, not an error of the pass. A name that is not valid text is skipped and counted.
- **Cost:** a pass of a million files is minutes at idle priority. A later optimization, **skipping a directory whose `mtime` did not change since the last index**, is not in the first version.

## Resources

The program runs from a **user timer**, with a unit that holds it back: `Nice=19`, `IOSchedulingClass=idle`, `CPUWeight=10`, `IOWeight=10`, `MemoryMax=512M`, `TasksMax=16`. The timer starts it five minutes after the session begins and then 30 minutes after it ended, with a random delay, **only on mains power** (`ConditionACPower=true`); on a laptop that is always on battery, the index is refreshed by "scan now" in the panel. The interval is an option of the NixOS module (`programs.sysdeck.finder`), and it is off by default like the other modules that start something.

## Security

- **Least privilege:** the program is the user's, with no capability. It confines itself with Landlock (`sysdeck-confine`, before anything else, as the services of the session do): it can read, and write only in the folder of the index. If the kernel has no Landlock, it says so and still runs, as the rest do.
- **The index is a hint and not a proof** (anti-TOCTOU, `toctou-audit.md`): before a path is copied or shown in Files, it is looked at again (it still exists, it is of the same kind); if it is gone, the panel says so and does not offer it.
- **The query is bounded**: 256 bytes, at most 500 results, at most 8 words. What is typed is only compared with the names; it is never a pattern, a command or a path that is opened.
- **No `unsafe`.** The workspace forbids it, and nothing here needs it.
- **A name is text for the screen:** control characters of a name are replaced before they are drawn, as `sysdeck-files` does, so that a file called as an escape sequence does not write to the terminal.

## The search

- Case-insensitive; the words of the query are separated by blanks and **all** of them must match. A word matches the name first and the path after.
- **Order:** the name that is the word, then the one that starts with it, then the one that has it, then the path that has it; and, among equals, the shorter path first.
- **A linear walk over the entries in memory.** For a million paths it is tens of milliseconds, which is below what is felt while typing. If a real index shows otherwise, an index of trigrams is the next step, and it is measured before it is built.
- The panel keeps the index in memory while it is open (at most the 256 MiB of the bound, in practice far less) and reads it again when the file changes.

## Steps

1. This record, and its rows in `AGENTS.md`.
2. `sysdeck-finder-index`: the format, the reader and the writer, with the bounds and tests with files that are cut, that count too much or are not text.
3. The walk, the exclusions and the trait `Filesystem` with one in memory.
4. The search and its order.
5. `sysdeck-finder-scan`: the program, the confinement, the units (`packaging/user`), and `programs.sysdeck.finder` in the NixOS module.
6. The panel and its registration (feature `finder`), with its catalogs in en-US and es-ES; copying a path with `Ctrl-Y`; "scan now" by starting the unit of the user manager.
7. **Show in Files** (last and apart, so that the Finder is useful without it): a way for a panel to ask the shell to open another panel on a path (`PanelView`, `app/handoff.rs`, as the log of a unit is asked), and Files taking it. The signature is kept as small as can be, since `PanelView` is shared by every panel.

Each step has its tests (unit, integration, mutation, types), is made one at a time and with a limit of memory, and does not leave a file of more than 300 lines.

## Decided with the user (2026-12-23)

- The home alone, names alone, a periodic walk, no `inotify`, no dependency, the index read with `std::fs` and not mapped (no `mmap`, which needs `unsafe` or a dependency that has it, and which a file that is cut turns into a signal).
- "Show in Files" is the last step and apart.
- The exclusions are fixed in the first version.
- 30 minutes, on mains power.

## Left open

- Whether the exclusions and the roots are editable (`config.toml`), after the cost of a pass is known.
- Whether skipping directories that did not change is worth its complexity.
- A search by content, if it is ever wanted, is a different feature with its own record.

## Step 2 built (2026-12-23): the format, the reader and the writer

- `sysdeck-finder-index` has `std` only (and `sysdeck-testutil` for its tests). `encode` and `decode` work on bytes, `write_atomic` and `load` on files, and every way in which bytes are not an index is an `Error` that says which: not an index (`BadMagic`), a version that is not known, a flag that is not defined, too many entries, cut short (`Truncated`), a kind or a path that cannot be (with the number of the entry), or bytes after the last entry.
- **The memory that is asked for is never more than the bytes could fill** (`room_for`): a header that says two million entries over a few bytes is a `Truncated`, not an allocation. The limits (2 000 000 entries, 4096 bytes a path, 256 MiB) are tried at their edges.
- **A file is read only if it is a regular file** (not a link, a pipe or a folder), and its size is looked at before it is read and again with a limit while it is read, so a file that grows is not read past the bound. There is a window between looking at the name and opening it; the folder is the user's, `0700`.
- **The write**: the index is encoded first (one that could not be read back is never written), then written to a file of the same folder (`create_new`, `0600`), put on disk (`sync_all`), and renamed over the old one. If anything fails the temporary file is taken away, and one that a pass that was killed left with the same number does not stop the next one. The folder is made `0700` if it was not there.
- **Tests**: every cut of an index is an error and never a panic; every corruption has its own case; and a deterministic generator changes the bytes of an index, cuts them and pads them tens of thousands of times: reading is a value or an error, and what is read can be written and read back the same.

## Step 3 built (2026-12-23): the walk

- **Behind a trait.** The walk asks a `Filesystem` for two things only: the names in a directory (at most a limit, and it says if there were more) and the number of the file system of a path. `RealFilesystem` is the disk; `MemoryFilesystem` is a fake that a test builds (another file system in the middle of the tree, a directory that cannot be read, names that are not text, links), so that cases a disk makes hard are tried in milliseconds.
- **A stack of its own, not the call stack**, so that a tree as deep as a path may be does not overflow it; each directory is read once, its names are sorted (two passes over the same tree make the same index), and the directories are read in the order of their names. What is held is bounded by the bound of the index: the room that is left is given to each directory as its limit, so a directory with more names than there is room for is cut without being read to its end.
- **What is `skipped`**: what the walk meant to take and could not. A directory that cannot be read (or whose file system cannot be asked about), a name that the file system could not give (an error in the middle of a directory), a name that is not text, and a path that is longer than 4096 bytes (what is under it is never reached). It is a count of whole numbers, saturating at the largest `u32`.
- **What is not `skipped`, on purpose**: the places that are left out (they are not listed and not entered); a link, which is listed as `Other` and **not followed** (so loops and links that leave the home are harmless); and a directory on another file system, which is **listed and not entered**. Counting those would give every user with a mount in the home a count that is never zero and says nothing.
- **The fixed exclusions** (`is_excluded`): `.cache`, `.cargo/registry`, `.rustup`, `.npm` and `.local/share/Trash` from the home only (the same name deeper is somebody's folder); `node_modules` wherever it is; `.git/objects` wherever it is; and `target`, **only beside a `Cargo.toml`** (a folder called `target` of a person's documents is kept). A directory that is called `Cargo.toml` is not a manifest.
- **`partial`** is set when the bound is reached with more to read (a directory was cut, or a name did not fit, or directories were left); an index that is exactly at the bound with nothing more is not partial. A home that cannot be looked at is an error (`Missing`, or what the file system said), not an empty index.
- **`home` is the real path**: a link in the name is not followed by the walk, so the program (step 5) is given the path after `canonicalize`.
- **Tests**: the fake and the real disk, each case of `skipped` and of what is not, the edges of the bound (4 names with bounds of 5, 4, 3 and 0), the order, the exclusions at and around their edges, a loop of links, a directory with mode 000, a name that is not text, and what is found written and read back.

## Step 4 built (2026-12-23): the search

- **The question** (`Query`) is bounded before anything is done with it: 256 bytes (blanks count), at most 8 words, and it is only ever compared with names. **Nothing, or only blanks, is an error (`Empty`) and not a list**: the panel shows its empty state and the age of the index. A word is a run of what is not a blank, in lower case; it is not a pattern.
- **How a word is found** (`Level`, best first): the name is the word, the name starts with it, the name has it, or only the folders above have it. A name is what follows the last `/`. Case is ignored; with a path of ASCII and a word of ASCII the bytes are compared as they are and **nothing is made for each entry** (this runs once for each of up to two million); a path with anything else pays for one lower-case copy of itself, and a word that is not ASCII is not in a path that is.
- **The place of an entry is that of its weakest word**: all the words must be found, and the entry is as good as the worst of how they were found, so that a name that has all of them comes before one that has one in a folder. The order of the words does not matter, nor does repeating one.
- **A total order, so that the same question over the same index gives the same list before it is cut**: the level, then the shorter path, then the path itself byte by byte (a capital before a lower case). The entries of the index may come in any order.
- **At most 500 results.** When there are more, the best 500 are put first by selection (`select_nth_unstable_by`) and only those are sorted: the cost is that of one walk, not of sorting a million.
- **Cost:** one walk over the entries in memory, with no index of its own to keep or to write. A test over 100 000 paths (a thousandth of the bound) runs with the rest of the suite in a fraction of a second; the real figure for a million paths is not measured yet (step 5 measures a real home). If it is not below what is felt while typing, the next step is an index of trigrams, and it is measured before it is built.
- **A directory and a link are found as a file is**; what the panel does with each is its own matter (step 6).

## Step 5 built (2026-12-23): the program, the units and `programs.sysdeck.finder`

- **`sysdeck-finder-scan`** (a library for the pieces that can be tried and a thin `main`): it takes `$HOME` and `$XDG_STATE_HOME` from the environment, and both must be absolute paths (the state is `~/.local/state` if it is not); it makes the real path of the home (the walk follows no link, not even the one in the name of the home), makes its folder (`0700`) **before** it confines itself, confines itself with Landlock (`sysdeck-confine`: from here on it can write only in that folder), and then walks, encodes and writes. The line of the journal says how the confinement went (a kernel without Landlock is said, and the pass goes on) and how many names were found, skipped, and in how long. It has no bus name, no socket and no network; it fails with a message, and a failed pass leaves the last index as it was.
- **A home that cannot be read is a failure and not an empty index** (found while testing the program: `$HOME` pointing at a file gave an index with nothing and a success). The root of the walk is the only directory whose failure ends the pass; below it an unreadable directory is only skipped and counted.
- **The units** are in `packaging/user/`: a `oneshot` service with `Nice=19`, `IOSchedulingClass=idle`, `CPUSchedulingPolicy=idle`, `CPUWeight=10`, `IOWeight=10`, `MemoryMax=512M`, `TasksMax=16`, and the hardening that the other user services have (no `ProtectSystem`, `ProtectHome` or `CapabilityBoundingSet`, for the reasons written in `sysdeck-clipboardd.service`: Landlock holds the writes back, and the user manager cannot apply capabilities); and a timer that starts five minutes after the session and then `@INTERVAL@` after the last pass **ended** (`OnUnitInactiveSec`, so two passes never overlap), with a random delay, only on mains power, and not on a pass that was missed (`Persistent=false`). No `StateDirectory=`: the program makes its own folder, which does not depend on what a user manager does with it.
- **NixOS:** `programs.sysdeck.finder.enable` (off) and `.interval` (`30min` by default; only `<number>min` or `<number>h`, so a typo is an error of the configuration). It installs the two units with the folder of the programs and the interval filled in, enables the timer, and builds `sysdeck-finder-scan` only if it is on. `nix/tests/finder-eval.nix` (no virtual machine) reads what is installed; four weakenings made by hand (`Nice`, a fixed interval, a timer that is not enabled, an interval that is not checked) make it fail. The deb, rpm and Arch packages do not install user units yet, as for the other user services (`packaging.md`).
- **What it costs, measured** on the machine where the work was done (a home on ZFS, 2026-12-23), at the priority of the unit (`Nice=19`, idle I/O, `CPUWeight=10`), with `crates/sysdeck-finder-scan/tests/measure.rs` (an ignored test that is run on purpose: `SYSDECK_FINDER_MEASURE_HOME=<folder> cargo test --release -p sysdeck-finder-scan --test measure -- --ignored --nocapture`):

  | Tree | Names | Walk | Index | Peak of the pass | Search (median) |
  | --- | --- | --- | --- | --- | --- |
  | `~/Projects` (repositories, worktrees, build folders) | 1 492 276 | 9.7 s warm, 30.6 s cold | 151 MiB | 221 MiB | 84 to 132 ms |
  | `/nix/store`, cut at the bound | 2 000 000 (partial) | 10.9 s | 136 MiB | 249 MiB | 135 to 140 ms |

  The home itself is not in the table: the shell of the assistant does not take its name, and the figures for it are left for the user to run (the command above, with `$HOME`).
- **What the measurement changed.** The first pass held **371 MiB** at its peak, because the file was built whole in memory (151 MiB more) before it was written: it is now written one entry after another (`check`, then `write_to` into a buffered file), and the peak is the index itself, **221 MiB**, so the two million names that the bound allows (about 250 to 300 MiB) fit in the 512 MiB of the unit with room. The search took **80 to 197 ms**; looking at whether the path has the word before it is classified, a filter by the first byte, and the test for ASCII made once for each entry and not for each word brought it to **84 to 132 ms**.
- **What is still open, and said so.** A search over a million and a half of names takes about 120 ms, and 140 ms at the bound. That is at the edge of what is felt while typing. The time is no longer in comparing bytes but in following one string of the heap for each entry (a million and a half of cache misses). The panel runs the search in a job (step 6), so the screen is not held, and a search that is no longer asked for can be dropped; **if that is not enough, the next step is to keep the paths in one block of memory with a list of where each begins**, which is a change of the shape of `Index` and not of the search, and it is made only if the home of a user shows that it is needed.

## Step 6 built (2026-12-23): the panel

- **`sysdeck-finder`** is a panel of the dashboard (feature `finder`, on by default, after Files). It only reads the index and looks at a path before it offers it; it changes nothing. `programs.sysdeck.modules.finder` appears in NixOS by itself, as for any panel.
- **The shape.** A **job** holds the index and does everything that takes time; the panel holds the line, the results and what was said, and asks the job with messages (`Search`, `Check`, `Scan`). So a search over a million and a half of names (about 120 ms) runs on a blocking task and never on the thread that draws. Requests are taken in batches and **only the last search of a batch is made**; every search has a number and an answer to an older number is dropped, so typing faster than the search answers neither queues work nor shows the answer to what was erased.
- **The index follows its file.** It is read when the panel is first shown; before each search the time of its file is looked at, and if a pass (the timer's, or another) wrote a new one it is read again and the results come again. After "scan now" the file is looked at every second for ten minutes, so the new index is shown when the pass ends, without a key.
- **Keys.** The line is text, so a letter is not a command: type to search; `Up`/`Down` and `PgUp`/`PgDn` select; `Ctrl-Y` copies the full path; `Ctrl-R` starts a pass now; `Ctrl-U` clears the line; `Esc` clears it and, with it empty, gives the focus back to the list. `Enter` shows the result in Files (step 7).
- **Copying checks first (anti-TOCTOU).** `Ctrl-Y` does not copy what the index says: the job looks again at the path (`lstat`, no link followed) and offers it **only if it is there and is still what the index said** (a folder where there was a file, or a link, is "changed"). A path with `..`, an absolute one or an empty one never gets that far. The clipboard is given only through `take_clipboard`, which the shell reads, so the panel is not tied to any clipboard. What it copies is the full path as text, nothing is opened or run. One known limit, in the open: `lstat` does not follow the last name but does follow a folder in the middle of the path, and a folder of the home can become a link between the pass and the key. It only changes which text is copied (the path is only text), and the check still says the last name is what the index said.
- **"Scan now"** starts `sysdeck-finder-scan.service` through the user manager of systemd over the session bus (`ZbusSystemd::session`, which the Services audit already uses): no new D-Bus code. If it cannot be started, the panel says why and does not wait for it. A pass that is already going on (asked for and not ended) is not asked twice.
- **What is shown.** The line typed; a line that says the last thing done (copied, gone, changed, the scan started or failed, the index made again), or what is wrong with the question (too long, too many words), or how the index stands (how many names, how long ago, cut short by a bound, how many could not be taken, scanning); and the results, each as its name in bold and the folder it is in muted, a folder ending in a slash. A name is text for the screen: control characters are replaced by `?`, so a file called as an escape sequence cannot write to the terminal. The empty states say what to do (no home, no index yet and the key to make one, an index that cannot be read, nothing found).
- **Where the index is** is `sysdeck_finder_index::plan`, moved there from the program so that the panel and the program cannot disagree about it, and the panel does not link Landlock.
- **Not verified:** it has been tried on a test terminal and with the real job over a real index, not by hand in a terminal, and the start of the unit through systemd was tried with a fake. `Ctrl-R` over the real user manager waits for a NixOS machine with `programs.sysdeck.finder.enable`.

## Step 7 built (2026-12-23): show in Files

- **The contract.** `PanelView` gets two methods with a default of `None`, as the log of a unit has: `take_reveal() -> Option<PathBuf>` (the panel that asks gives the path once) and `reveal(&Path) -> Option<Vec<Job>>` (the panel that shows files takes it). `app/handoff.rs` has one more branch, which selects the first panel that takes it and gives it the focus. No other panel changes.
- **Looked at first (anti-TOCTOU).** `Enter` asks the job for the same look as `Ctrl-Y` (`lstat`, no link followed, `Check` with what it is for: `Then::Copy` or `Then::Reveal`), and the path is handed over **only if it is there and is still what the index said**. If it is not, nothing moves and the line says "it is no longer there" or "it is no longer what the index said" (the same words for copying and for showing). The path that goes is the full path of that look, never the one the index holds.
- **Files refuses what is not plain.** `reveal` takes only a path that is absolute and written in full: no `.`, no `..`, no empty part, no slash at the end, and a name that is text. The root has no name and is refused. It is also refused **while a line, a dialog or a question is open** in Files, so that what was being done is not lost.
- **What it does.** The folder of the path is entered and the cursor is put on the name: a file, a link (**shown, not followed**) or a folder (**selected in the one above, not entered**; `l` or `Enter` goes in). A filter that would hide it is cleared. **A hidden file** (a name that starts with a dot) turns the hidden entries on, and Files says so, so that the user is not left in a folder where the cursor is lost; it stays on until `.` is pressed. A Files panel that was never shown goes there when it is first shown.
- **Not verified:** by hand in a terminal with both panels; it is tried with the real Finder panel up to the path it hands over, with the shell and a fake that takes it, and with the real Files panel on a fake disk. The two real panels together, over a real index and a real disk, are not.
