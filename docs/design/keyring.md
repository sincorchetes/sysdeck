# Keyring

Decided 2026-12-17 (asked for by the user, who chose **to unlock it with the login password from the start**, and **to build first the store, the one-time codes and the panel**). A keyring for the user's session: it keeps passwords, other secrets, **one-time codes (TOTP)** and the **passwords of the Wi-Fi and VPN networks of NetworkManager**, in a file that is encrypted, with a panel in the dashboard, a modal window for the graphical session, and, later, the freedesktop Secret Service for other programs. What is built so far: `sysdeck-vault` (stage 2) and `sysdeck-keyringd` (stage 3a); the rest is not, and this is the record that is read before it is.

## What it is made of

| Crate | What it does |
| --- | --- |
| `sysdeck-vault` | The library: the format of the file, the encryption, the keys, the entries and the one-time codes. No D-Bus, no graphics, no `unsafe`. |
| `sysdeck-keyringd` | The service of the session: an unprivileged **user** service on the **session bus** (`org.sysdeck.Keyring1`) that holds the key while the vault is unlocked. It is the only program that ever has the key. |
| `sysdeck-keyring` | The panel of the dashboard (icon of its own in `tools/icon-font`). |
| `sysdeck-keyring-prompt` | The modal window of the graphical session, drawn with `sysdeck-canvas` as `sysdeck-polkit` is. The TUI has its own box for the same questions. |

Nothing of this is privileged, and the service never runs as root: a user's secrets are the user's, and what reads them is whatever runs as that user and the service lets (see "Who may ask").

## The file

`~/.local/state/sysdeck/keyring/<name>.vault`, rights `0600` in a folder `0700`, made as the files of the SSH keys panel are (`create_new`, never a link). Written by a temporary file in the same folder, `fsync`ed and renamed over the old one, which is kept once as `.bak`.

- **Content.** A header (magic, version, the parameters of the derivation, the slots) and a body that is encrypted: the entries. Each entry has an id, a kind (`password`, `secret`, `totp`, `network`), a name, attributes (user name, address, the UUID and the setting of a NetworkManager connection...), the secret, notes, and the times it was made and changed.
- **Encryption.** The body is encrypted with **XChaCha20-Poly1305** under a **master key of 32 random bytes** (from the system's generator, `getrandom`), with a random nonce at each write; the header is the associated data, so a header that was changed does not open.
- **Slots** (as LUKS has keyslots). The master key is written once for each slot, encrypted under a key that **Argon2id** derives from a password, with a salt and a nonce of its own. Kinds: `login` (the password of the user's login), `own` (a password of the keyring alone, optional) and, later, `recovery`. Any slot opens the vault; a password that is changed rewrites its slot, not the body.
- **Argon2id parameters:** 64 MiB, 3 passes, 1 lane, as written in the file. **What is read from a file is untrusted**: parameters outside a fixed range (memory up to 256 MiB, passes up to 10) are refused, so that a file that was made for it cannot ask for gigabytes; the number of slots (8), the entries (4096), the size of a secret (64 KiB) and of the file (16 MiB) are bounded before anything is allocated, and a file that is not whole is an error, never a panic.
- **Dependencies** (licenses are looked at when each is added, as the rule asks): `argon2`, `chacha20poly1305`, `zeroize` (already there), `getrandom`, and `hmac`, `sha1`, `sha2` for the codes.

## Unlocking with the login password

The vault is unlocked by the **password of the login**, as gnome-keyring does with its PAM module, **without a PAM module of ours**: a module is a library that PAM loads, written with `extern "C"` and `unsafe`, and the only crate of ours that may have `unsafe` is `sysdeck-pam`. So:

1. **At login (second stage, after the service exists).** The login manager's worker (`sysdeck-entry-worker`) already holds the password during its conversation with PAM. It would hand it, in a **pipe** (never an argument, a variable or a file), to a small program that `sysdeck-session-exec` starts **as the user**, which gives it to the user's `sysdeck-keyringd` the way a passphrase is given to `sysdeck-zfsd` (a pipe whose read end travels as a file descriptor) and exits. This touches the login manager, so it is **decided and reviewed on its own** (`login.md`, `pam-binding.md`) before it is written, and it only exists for the sessions that our login manager starts.
2. **By hand, always.** Anywhere else (a session of another login manager, `ssh`, a text console, a keyring that was locked) the **modal** asks for the password, and any slot opens the vault.
3. **When the password was changed** (`passwd`, an administrator): the `login` slot does not open any more, since nothing of ours is in the stack of `passwd`. The modal then says so and asks for **the old password once**, opens the vault with it and **rewrites the `login` slot with the current one**, which the login has just given. If the old one is lost the vault does not open, which is what a vault is for; an `own` slot or a `recovery` slot is how that is avoided.

The first stage of the build (below) has the slots and the modal, so it **works with the login password typed by hand**; step 1 is added after.

## Locking

The key is wiped (`zeroize`) and the service says it is locked, and a locked service lists nothing (even the names of the entries are in the body), **when any of these happens** (asked for by the user: *with a combination of keys, and whenever the session is locked, a suspension included*):

1. **The user asks, with a combination of keys.**
   - **In the graphical session,** a shortcut of `wm.conf` (`compositor.md`, "The file `wm.conf`"), which the user chooses and which is not bound by default so that it takes no key that someone else uses: `bind mod+shift+k exec sysdeck-keyringd lock`. `sysdeck-keyringd lock` is the same program as the service, started with that word: it calls `Lock` on the session bus and exits, with no secret anywhere. The shortcut also runs while the vault is unlocked and a program has the focus, since the compositor takes it; **behind the lock screen it does not run** (only the keys of the laptop, locking again and the power button do), which is right: by then the vault is locked already.
   - **In the dashboard,** `L` in the panel locks at once (the panel has no global key, as no panel has), and the modal has a button for it.
2. **The session is locked**, by any way it is locked: the idle time (`sysdeck-sessiond`), `loginctl lock-session`, the lock key of `sysdeck-wm`, the lid. The service listens to the **`Lock` signal of the session in `systemd-logind`**, as `sysdeck-wm` does (`lock.md`, "Locking by itself"), on the system bus (a read of a signal, nothing else, from a service that has `AF_UNIX` and no more), and wipes the key **when the signal comes, before the lock screen is drawn**.
3. **The computer goes to sleep** (suspend, hibernate, hybrid sleep): the service listens to **`PrepareForSleep(true)`** of the manager of logind and takes **a delay inhibitor** of its own, as `sysdeck-sessiond` does, so that **the key is wiped before the machine sleeps** and the inhibitor is let go once it is. A machine that wakes up finds a locked vault whatever the lock screen did. A session that sleeps without being locked first (the lid on a machine that is told not to lock) is covered by this, not by 2.
4. **Nothing was asked for a time** (a time of its own in the configuration, **15 minutes** by default, with a value for never, which the panel warns about).
5. **The session ends** (the user service stops: the key is in the memory of the process, and the process goes).

Locking does not depend on any other: **each is enough**, and a vault that cannot be told it is locked (the signal is missed) still locks by 4. After a lock the first thing asked is the password, in the modal.

## Post-quantum

**The keyring uses no public-key cryptography, so there is nothing in it for a quantum computer to break** (decided 2026-12-17, asked by the user). XChaCha20-Poly1305 with a key of 256 bits and Argon2id are symmetric: the best that is known of a quantum computer against them (Grover) halves the security of the key, to 128 bits, which is out of reach. What a quantum computer breaks is RSA and elliptic curves (Shor), and the vault has neither. **The weak point is the password,** which a quantum computer does not make easier to guess than a classical one does, and which Argon2id makes dearer. If the vault is ever **shared between computers** (not covered), whatever agrees on keys has to be hybrid (X25519 with ML-KEM), and that is decided then. Outside the keyring: the encryption of ZFS and LUKS is symmetric and stays as it is; the SSH keys and the keys of WireGuard are public-key and will have to move, which OpenSSH is doing by itself (hybrid key exchange); a **preshared key** for WireGuard (symmetric, 256 bits) is a change for the VPN panel that this record does not make.

## What the service says, and to whom

`org.sysdeck.Keyring1` on the session bus. Methods: `Unlock`, `Lock`, `Status`, `List` (names and kinds), `Add`, `Change`, `Delete`, `GetSecret`, `Code` (the code of a TOTP entry now, and the seconds it lasts).

- **Secrets never travel in a message.** A secret that goes in (`Add`, `Change`, `Unlock`) is **a pipe**, and a secret that comes out (`GetSecret`) is **a pipe too**: written whole and closed by the service, whose read end is sent as a file descriptor. This is the way a passphrase goes to `sysdeck-zfsd` (`volumes.md`), and for the same reasons: the bus daemon holds no copy, and a message is not wiped. Names, kinds, attributes and the one-time codes (which are worth thirty seconds) are ordinary arguments.
- **Who may ask.** Every call is **from the same user** (the bus of a session is that user's). The service looks at who asks (`GetConnectionCredentials`: the process and its executable). **The panel and the prompt of sysdeck are the owners** (their executables are known); any other program, when the Secret Service arrives, has to be **allowed by the user** in the modal (*once*, *while this session lasts*, *always*), and the answer is kept by the executable and the entry. This is why the Secret Service is a decision of its own.
- **The modal.** The service asks the user through **one prompter at a time**: the panel, if it is open on the screen, else `sysdeck-keyring-prompt`, which D-Bus starts in a graphical session. Both only draw the question and give back the answer; neither can read the vault.
- **Journal.** Every call is noted (who, what, which entry by its name), **never a secret**, as the other services do (`sysdeck-audit`).

## One-time codes (TOTP)

`totp` entries hold a secret in base32 and the parameters of RFC 6238: **SHA-1** by default, **SHA-256** and **SHA-512**, **6 to 8 digits**, a period of **15 to 120 seconds**. They are added by typing the secret or by an `otpauth://totp/...` address, which is read with the same limits as everything that comes from outside. The code is **computed in the service**: the panel gets the code and the seconds it has left, **not the secret**, which only comes out by `GetSecret` with a request from an owner. The panel draws the code with a bar that counts down and copies it to the clipboard; **`sysdeck-clipboard` is told that it is sensitive, does not keep it in its history and clears it after 30 seconds** (what it needs for that is checked when it is built).

## The Wi-Fi and VPN passwords of NetworkManager

NetworkManager asks **agents** for the secrets of a connection (`org.freedesktop.NetworkManager.SecretAgent`, on the **system bus**, with `AgentManager.Register`), and it only does it for secrets that the connection says are **owned by an agent** (`psk-flags=1` in Wi-Fi, the same for a VPN's password), as `nm-applet` and gnome-keyring do. So `sysdeck-keyringd` registers as an agent while the session lasts and answers `GetSecrets`, `SaveSecrets` and `DeleteSecrets` with `network` entries keyed by the UUID of the connection and the name of the setting. Then the password is no longer in the file of the connection (which is readable by root), and it is in the vault. A locked vault answers to NetworkManager with the modal. What the Network and VPN panels do about the flag (offering **store in the keyring** when a password is typed) is decided when this stage is built.

## Hardening

- No `unsafe`, as everywhere (`AGENTS.md`). **That means no `mlock`**: a secret can reach swap. This is a residual risk and it is written in the panel's help; whoever cannot accept it uses encrypted swap.
- The service does not dump core (`RLIMIT_CORE` at 0) and is not traceable by processes of the same user (`PR_SET_DUMPABLE` at 0), with the safe functions of `rustix`.
- Secrets are `Zeroizing` from the moment they are read to the moment they are written, `Debug` never shows them, and the boxes that ask for them show stars and wipe their memory (`OptionRow::secret` of `sysdeck-panel`).
- The unit of the service (`systemd --user`): `NoNewPrivileges`, `ProtectSystem=strict` with only the folder of the vault writable, `PrivateTmp`, `MemoryDenyWriteExecute`, `RestrictAddressFamilies=AF_UNIX`, `SystemCallFilter=@system-service`.
- **What is not defended:** a program that runs as the same user and can read the memory of the service or the screen, or type in the modal, is the user as far as the system can tell; a vault that is unlocked is unlocked for the user's programs that the service lets in, as with any keyring.

## How it is built, in pull requests

1. **This record.**
2. **`sysdeck-vault`:** the format, the slots, the encryption, the entries, the codes. With unit tests, tests of malformed and hostile files, mutation, and the vectors of RFC 4226 and RFC 6238.
3. **`sysdeck-keyringd` and the panel `sysdeck-keyring`**, in two parts. **3a, the service (built, #34):** the methods of the bus, the pipes, the five ways of locking, the hardening of the process, `sysdeck-keyringd lock`, and the user unit and activation file in `packaging/user/` (not wired into the Makefile or the NixOS module yet: that is reviewed apart; found on the virtual machine: the sandbox cannot start if the folder is not there, so systemd makes it). **3b, the panel (built):** `sysdeck-keyring`, with its icon (a safe, `U+F2C1`), the boxes for the password and the entries, the strength meter, the list, the codes with their bar, and copy to the clipboard. Both tried on the virtual machine (`nix/tests/`).
4. **The modal window** `sysdeck-keyring-prompt` and its prompter protocol (built, see "As built in 4").
5. **The agent of NetworkManager** and what the Network panels do with it.
6. **Unlocking at login** (the worker of the login manager; reviewed apart).
7. **The Secret Service** (`org.freedesktop.secrets`), with the grants per program.
8. **Importing** from Bitwarden, LastPass, KeePass and KeePassXC, 1Password and Passbolt (see the section above).

**Not covered:** keys of GPG or SSH (the SSH keys panel has its own agent), importing from gnome-keyring (the other managers are in "Importing"), a browser extension, hardware keys, and sharing a vault between computers.

## How strong a new password is (decided 2026-12-17, asked for by the user)

When a password is typed to be **kept** (a new entry or a changed one), the box says **weak, moderate or strong** as it is typed, with the reasons (short, one kind of character, a repeated character, easy to guess, made of the user's own words), as the panel of the SSH keys does for the passphrase of a new key. It is `sysdeck-strength`, a small crate that the keyring, the SSH keys panel and whatever asks for a new password share; it uses `zxcvbn` (MIT; dictionaries and patterns, offline, nothing sent) and adds three rules: **under 8 characters it is weak, under 12 it is at most moderate**, and **what holds the name of the entry or the user name is at most moderate**. It **only tells**: the user may keep a weak password, since an entry is often a password that somebody else chose; what it never does is send the password anywhere, and the copy that is rated is wiped. It cannot know that a password is in a leak (that needs the network, which the keyring does not use), and it says so in the help. For the list of the panel, entries with a weak password are marked, and so are those that **share the same password** (compared in the service, and only whether two are equal is said, never the password).

## Importing from other managers (decided 2026-12-17, asked for by the user)

The keyring takes what the user already has in **Bitwarden, LastPass, KeePass and KeePassXC, 1Password and Passbolt**, so that nobody has to type it again. It is not a requirement of the first stages: it needs the vault, and it is built after the panel (stage 8 below).

| Origin | File | How |
| --- | --- | --- |
| Bitwarden | JSON not encrypted, or CSV | `serde_json` and `csv`; logins, notes, the `totp` address, folders, extra fields |
| LastPass | CSV (`url, username, password, extra, name, grouping, fav`) | `csv`; secure notes by their `NoteType` |
| KeePass, KeePassXC | **KDBX 3 and 4**; or the CSV and XML they export | the `keepass` crate (MIT, pure Rust): the AES, Twofish and ChaCha20 ciphers, AES-KDF and Argon2; the key is a password, a key file or both, asked in the modal |
| 1Password | **`.1pux`** (a zip with `export.data`, a JSON); the CSV loses data | the `zip` crate (MIT), reading **only** that one member |
| Passbolt | **none of its own** (what it keeps is encrypted with OpenPGP in the browser); it **exports KDBX and CSV in the formats of the others** | covered by those |
| Bitwarden, encrypted | JSON protected with a password (PBKDF2 or Argon2id with AES-256-CBC and HMAC) | last, if it is wanted |

**Rules** (the file comes from outside, so it is untrusted like anything else):

- **Bounded before anything is allocated:** the file (64 MiB), the entries (the 4096 a vault holds: more is refused with the number, not cut), every text field, the members of a zip (a few, never more than 64 MiB once uncompressed, only the one that is read), and what a KDBX asks of its derivation (the same ranges as a vault). A file that is not whole or not what it says is an error with the line or the place, never a panic.
- **Nothing is written in plain:** the importer reads, makes entries in memory that is wiped, and gives them to the service **in pipes** as everything else; it makes **no temporary copy**, writes no log with a secret, and the preview shows names and counts, never a password. The key of a KDBX and the password of an encrypted file are typed in the modal and go in a pipe.
- **A preview before anything is kept:** *312 entries, 14 with a one-time code, 9 that are already in the vault, 41 with a weak password* (by `sysdeck-strength`), with what will be done to the ones that are there already: **skip**, **replace** or **keep both** (the user chooses; an entry is "the same" if name, user name and address are). Nothing is changed until the user confirms, and then **one write** makes it all or nothing.
- **What does not fit is said:** what the vault has no place for (attachments, history of changes, custom icons, the types of 1Password that are not logins or notes) is **left out and counted** in the preview, not dropped without a word. One-time codes are taken from `otpauth://` addresses and from the fields that KeePass and 1Password keep them in, and checked like the ones that are typed.
- **The warning that matters:** nearly all of those files are **a plain text with every password**. The dialog says so, advises exporting to a folder that is thrown away or to an encrypted disk, and says that deleting a file does not make it unreadable on an SSD or on a copy-on-write filesystem (Btrfs, ZFS), where the old blocks may stay. It does not delete the file itself: the user chose where it is, and what a deletion promises is false.
- **Export** (to KDBX, so that nobody is tied to the keyring) is wanted, **not decided here**.

Stage 8 of "How it is built" is this: first Bitwarden (JSON and CSV), LastPass and the CSV and XML of KeePass; then KDBX, which covers Passbolt; then 1Password; then the encrypted JSON of Bitwarden, if it is wanted.

## As built in 3a (the service)

- **Methods:** `Status` (is there a vault, is it unlocked), `Create`, `Unlock`, `SetPassword` (each takes the password in a pipe), `Lock`, `List` (id, kind, name, attributes), `Add`, `Change` (the kind of an entry never changes), `Delete`, `GetSecret` and `GetNotes` (each gives a pipe), `Code`. **Signals:** `Locked` and `Unlocked`. Errors are named `org.sysdeck.Keyring1.Error.*` (`NoVault`, `Exists`, `Locked`, `Password`, `Missing`, `Invalid`, `Failed`).
- **One vault,** `main`, in `~/.local/state/sysdeck/keyring/` (`$XDG_STATE_HOME`; the unit asks systemd for it with `StateDirectory=`, which makes it for the user alone before the sandbox closes, and the service is told where in `$STATE_DIRECTORY`). Every change is made on a copy and written first; only a copy that reached the disk replaces the one in memory.
- **Idle time:** `SYSDECK_KEYRING_IDLE_MINUTES`, 15 by default, `0` for never. Any call that touches the vault starts the wait again. The setting in the configuration file comes with the panel.
- **Who may ask is not built yet:** the bus of a session is the user's, and every program of the user may ask. The journal notes the unique name of the caller and what it did (the name of an entry, cut to 40 characters, never a secret). Telling the panel and the prompt from other programs is done with the Secret Service (stage 7), when there is a program to tell apart.
- **The derivation of the key** (a quarter of a second or more, 64 MiB) runs on a thread of its own: the bus is answered on its own executor, not on Tokio, so `spawn_blocking` is not there.
- **Tests:** the state, the pipes, the methods over a private bus, and the three ways of locking by themselves (the `Lock` signal of the session, `PrepareForSleep` and its inhibitor, the idle time) against a fake `systemd-logind`. Not tried yet on a real session or on the virtual machine.

## As built in 3b (the panel)

- **`sysdeck-keyring`** is a client of the service on the session bus (the proxy and the pipes are in `sysdeck-core::keyring`, shared with the service) and never has the key. It is in the sidebar after SSH keys.
- **Keys:** `j/k` select, `Enter`/`c` copy (the secret, or the code of a one-time entry), `a` add, `e` edit, `x` delete (asks first), `L` lock, `u` unlock, `P` change the password, `r` ask again. With no vault `Enter` makes one; with a locked one `Enter` asks for the password.
- **Strength:** a new password of the vault, and the secret of a new `password` entry, show weak, moderate or strong as they are typed (`sysdeck-strength`). It only tells.
- **Editing:** an empty secret or empty notes keep what the entry has (the panel asks the service for them and sends them back). The attributes the panel does not show (the UUID of a network, for example) are kept.
- **Codes:** the panel asks for them every second while an entry has one, and draws a bar that empties and turns to a warning in the last five seconds.
- **Idle time:** the panel's own reading (`Status`, `List`, `Code`) does **not** count as someone using the keyring, or an open panel would keep it open forever. A key press tells the service (`Touch`), at most once every 20 seconds, while the vault is open.
- **The clipboard:** what is copied goes to the clipboard as the other panels do; that it is **sensitive, not kept in the history and cleared after 30 seconds** needs `sysdeck-clipboard` to be looked at, and is **not done yet**.
- **Not done:** showing a secret on the screen, notes in the list, the kind `network` (the service's), and moving an entry between kinds.
- **Which session** (found out while writing the virtual machine test): a user service lives in `user@.service` and **is not in any session**, so `GetSessionByPID` fails for it and `XDG_SESSION_ID` is not in its environment. The service therefore hears the `Lock` signal of **every** session on the system bus and acts when the session is **one of the user's** (`GetUser(uid)`, property `Sessions`); if logind cannot say, it locks anyway, since locking too much is the safe mistake.

## Tried on the virtual machine

`nix/tests/keyring.nix` boots NixOS with logind, polkit, a session bus and a session of `alice`, installs the unit and the activation file of `packaging/user/` as they are, and drives the service with `busctl` (how to run it is at the top of the file). It passes (128 s). It checks: the bus starts the unit; the sandbox lets the service write its folder, which is `0700`, and the vault file is `0600` and has no secret in clear; the process has no core dump and is not dumpable; **a monitor of the session bus sees no password, secret or one-time secret in any message**; the code of a one-time entry; the delay inhibitor of `sleep` is held; **`loginctl lock-session` wipes the key** and a locked keyring answers "locked"; a wrong password opens nothing; `sysdeck-keyringd lock`; **after a minute unused it locks, and a `Touch` postpones it**; and the journal has what was done and no secret.

What it found, that the unit tests could not: the sandbox did not start without the folder (now `StateDirectory=`); the service was in no session, so it could not look its session up (now it hears all of them); logind refuses the inhibitor without polkit (a desktop has it); and `Lock` is only sent to graphical sessions. **Not tried:** a real suspend (the machine cannot), and the panel on a real terminal with the keys.

## As built in 4 (the modal window and the prompter protocol)

- **The protocol** (`sysdeck-core::keyring::prompt`). A **prompter** is a program on the session bus, `org.sysdeck.KeyringPrompt1`, with one method: `Ask(kind, details) -> (answered, fd)`. It shows a question and gives back what the user typed **in a pipe** (`answered` is false and the pipe empty if the user closed the box). It never reads the vault. Kinds: `unlock` (the password of a vault that is there) and `create` (a new password, asked twice by the prompter itself). The one detail is `attempts_left`, set when the last answer was wrong. The kind for the old password after a `passwd` comes with the login stage (6).
- **The service asks** with `UnlockWithPrompt` on `org.sysdeck.Keyring1`: for a program that needs the vault open and has no box of its own (the agent of NetworkManager and the Secret Service, later). It asks, tries what comes back, asks again on a wrong password (**5 tries**, and the prompter is told how many are left), and returns when the vault is open, or says why not: `Cancelled`, `NoPrompter` (no window could be started), `TooManyTries`. **One question at a time:** whoever comes while one is on the screen waits for it and finds the vault open. It may take as long as the user does, so a caller sets a long timeout.
- **`sysdeck-keyring-prompt`** is the prompter of a graphical session: the bus starts it (`packaging/user/org.sysdeck.KeyringPrompt1.service.in`, which needs `WAYLAND_DISPLAY` in the activation environment, as the session of `sysdeck-wm` already sets with `dbus-update-activation-environment`). It draws a box over everything with the keyboard to itself, as `sysdeck-polkit` does, masks what is typed (at most 32 marks), shows the strength of a new password and that nothing can recover it, and refuses a second question while one is open. The panel has its own box for the same questions; making **the panel a prompter** when it is open on the screen (the design above) is not built, since the panel already asks by itself.
- **`sysdeck-overlay`** is what the windows that ask for a password share: the layer-shell box, the keyboard and the painting. `sysdeck-polkit` and `sysdeck-keyring-prompt` are now a few lines each, and `sysdeck-lock` and the two share `sysdeck_core::hardening` (no core file, not traceable).
- **Tried on the virtual machine** (`nix/tests/keyring-prompt.nix`, 42 s): headless `sway` (it has the layer shell), `wtype` as the keyboard, the real service and bus. A new keyring (the two passwords that differ are told so, then the same two make it), a locked one (a wrong password says "Attempts left: 4" and asks again, the right one opens it), and Escape, which leaves it locked and says "closed" to the caller. Pictures of the box are in the outputs. **Not tried:** in `sysdeck-wm` itself (the polkit window, which now uses the same code, was not run again there; the unit tests of its words pass).

## As built in 5 (the agent of NetworkManager)

- **`sysdeck-keyringd` is a secret agent** (`org.freedesktop.NetworkManager.SecretAgent`, identifier `org.sysdeck.keyring`) **on the system bus**, and tells NetworkManager about itself (`RegisterWithCapabilities`, `Register` for an older one) when it starts and **every time NetworkManager comes back**. The unit still has only `AF_UNIX`; the system bus is a socket.
- **What it keeps:** one entry of kind `network` for each setting of each connection, found by the **UUID** of the connection and the name of the **setting** (attributes `uuid`, `setting`, `connection`; the name is `<connection> (<setting>)`), with the secrets as one text (JSON) of names and values. Settings: `802-11-wireless-security`, `802-1x`, `wireguard` (its private key) and `vpn` (the map of secrets of the plugin). Names are checked and counts and lengths bounded, on the way in and again on the way out.
- **`GetSecrets`:** the kept secrets of that setting, in the shape NetworkManager wants (a VPN keeps them together in `vpn.secrets`). **If nothing is kept, or NetworkManager says what is kept was wrong (`REQUEST_NEW`), the answer is "no secrets"**, so that the next agent gets its turn: the Wi-Fi and VPN panels of the dashboard ask the user with their own boxes, and what they get is then **kept by `SaveSecrets`**. No box was made for many fields: the prompter only asks for a password.
- **`SaveSecrets` and `DeleteSecrets`:** keep what NetworkManager hands over (it only hands over secrets whose flags say an agent owns them) in place of what was kept, and forget everything kept for a connection when it goes.
- **A keyring that is locked:** `GetSecrets` opens it by asking the user **only if the request may ask** (`ALLOW_INTERACTION`); `SaveSecrets` and `DeleteSecrets` ask too, and if the user closes the question or there is no window, **nothing is kept and nothing is said to NetworkManager**. **A machine with no keyring at all is left alone:** nothing is kept and nobody is asked, so that nobody who never made a keyring sees a window.
- **Tried on the virtual machine** (`nix/tests/keyring-nm.nix`, 22 s), with the real NetworkManager and a wired 802.1X connection (it asks for a secret with no hardware): NetworkManager **registers the agent**; adding the connection with `password-flags=1` makes it **keep the password** (and it is not in the file of the connection); bringing it up **asks the agent**; locked and with nobody to ask it answers "no secrets"; deleting the connection **forgets it**; no secret is in the journal.
- **Not done (5b):** the Wi-Fi and VPN panels have **no option yet to keep the password in the keyring**, which is what sets the flag that makes the secret agent-owned (`psk-flags=1`); today they write it in the connection. The `WireGuard` preshared key (a flag of each peer) and the cancelling of a question that NetworkManager gave up on are not done either.

## As built in 5b (the Wi-Fi and VPN panels)

- **The option** is a key in each panel, **`K`**, that says where the password of what is **new** goes: **to the keyring** (when it is open) or **into the connection** as before (the password in the profile, which root can read) or, for a VPN, asked each time. It is on by default. **What the panel says** is a line of its own: *Passwords: keyring*, *Passwords: connection*, or *Passwords: connection (keyring not open)*, so that nobody thinks a password is in the keyring when it is not. The panel **asks the service whether the keyring is open without starting it** (`sysdeck_core::keyring::is_open`: the name of the service must be on the bus before it is asked), so that a user who never made a keyring never starts one.
- **Wi-Fi:** the password typed to join a network, or a hidden one, is sent with the flag that makes it **owned by an agent** (`psk-flags=1`, and `wep-key-flags=1` for a WEP key), so NetworkManager does not write it in the profile and hands it to the agents, which keep it: the keyring of sysdeck (`SaveSecrets`). A login of 802.1X (its own form) and the WPA-Enterprise networks still go into the profile.
- **VPN:** an OpenVPN file that has a password is imported with `password-flags=1` and not `2` (asked each time): the first time the user types it, NetworkManager hands it over, and the next time the keyring gives it. If the keyring is locked or not there, **the user is asked as before**, so nothing is worse than it was. **A WireGuard profile is left as it is on purpose:** its private key stays in the profile, because with the key owned by the keyring a locked keyring would leave a connection that cannot come up and a key that the user cannot be asked for. Moving it is a decision of its own.
- **If the keyring locks between the check and the saving,** the password is simply not kept and NetworkManager asks for it the next time: the panels' own boxes do it, as they did.
- **Tried on the virtual machine:** `nix/tests/keyring-nm.nix` adds a Wi-Fi connection with `wifi-sec.psk-flags 1`, as the panel does: the agent keeps it, it is **not in the file** of the connection, and it goes when the connection does. **Not tried:** the panel itself against a real NetworkManager with a Wi-Fi card (the machine has none; the fake of the tests checks what the panel sends).

## Stage 6, unlocking at login (decided 2026-12-18, asked for by the user)

The text above says what the stage is; this is how it is built and why, **before** any of it is written, because part of it is in the one place where passwords are handled before anyone is logged in. It is built in **three parts, each its own pull request**, and **the privileged part stays off until someone other than its author has reviewed it** (`AGENTS.md`, "Security").

### What it must not do

- **Never hand the login password to anything that is not the user's own `sysdeck-keyringd`.** A password in an argument, an environment variable, a file, a log or a bus message is a failure. It travels in pipes and sits in memory that is wiped.
- **Never give a way in that the user did not choose.** The vault opens with the login password **only if it has a `login` slot**, which exists only because the user made it (when the keyring is made, or later with a key of the panel). A vault with only an `own` slot is never opened, or given a new slot, by the login.
- **Never make the login worse.** Whatever goes wrong here (no keyring, a service that does not answer, a changed password), the session starts as if this did not exist. It is best effort, in a process that is not in the way.
- **Never keep the password longer than it takes.** The worker holds it from PAM's answer to the hand-over and wipes it; the helper holds it from its input to the call and wipes it; the service holds it (only if it did not open the vault, see "changed") for a few minutes, and not while locked.

### The three parts

1. **The service side** (no privilege; first). `UnlockWithLogin(password)` on `org.sysdeck.Keyring1`: opens the vault if the password opens a slot; if it does not and the vault **has a `login` slot**, the password is **remembered for ten minutes, in memory, until the vault locks**. The next time the vault is opened with **any** password (the panel, or the prompter, which says that the login password changed and asks for the previous one), the **`login` slot is rewritten with the remembered password**. So a password changed with `passwd` costs one typed password, once, and a keyring made with a wrong "login password" mends itself the same way. The panel gets a choice when the keyring is made (*open it with my login password*, the default, or *a password only for the keyring*) and a key to add or remove the `login` slot later.
2. **The helper** `sysdeck-keyring-login` (no privilege). Run as the user, it reads the password from its input (bounded, and not a terminal), **waits for the bus of the user's session** (the user manager starts after the PAM session opens; a few seconds at most), calls `UnlockWithLogin`, wipes, and exits. Whatever it finds (no bus, no service, no vault, no `login` slot, a wrong password) is said in one line to the journal and is **not an error of the login**.
3. **The login manager** (privileged; last, and off). The worker keeps a `Secret` copy of the answer to the **one hidden question** of the attempt that got the user in (the conversation of PAM is already relayed through it), and after the session is open and the greeter has left, starts the helper **as the user through `sysdeck-session-exec`** with `--keep-input`, the password on the same pipe, after the environment. No `fork`, **no new `unsafe`** and nothing new in `sysdeck-pam`. It runs **only if a file of the administrator turns it on** (`/etc/sysdeck/keyring-login`), and only for logins that our manager starts. **What gets reviewed:** the new input mode of `sysdeck-session-exec`, and the lines of the worker that keep and hand over the password.
   - *Why not `pam_get_item(PAM_AUTHTOK)`:* tried first, and `libpam` answers `PAM_BAD_ITEM` to an application that asks for the token, so it was dropped and `sysdeck-pam` left as it was.
   - *Only if it is unambiguous:* more than one hidden answer in the attempt (a token after the password) means there is no way to know which one is the password, and nothing is kept. A failed attempt keeps nothing for the next.

### Why this and not the usual

- **gnome-keyring** does it with a **PAM module in the stack** that sees the password as the other modules do. A module of ours would be a library that PAM loads into every program that uses the stack (`sudo`, `su`, `sshd`), with `unsafe` and a `.so` to keep: the exception in `AGENTS.md` is for `sysdeck-pam` only, and a module is more than that. The worker already has the password, in the one program that is ours.
- **Asking the keyring over D-Bus from the worker** would put a D-Bus client in the privileged process, and `root` connecting to the bus of a user is the wrong direction. A helper that runs **as the user** and connects to **its own** bus is the right one.
- **Autologin and a password that PAM did not check** are not covered: the password has to be one that PAM accepted a moment ago.

### Not covered

A session started by another login manager, by `ssh` or by a text console (the modal asks); a login with a one-time code or a smart card (there is no password to hand over); and **the case where the user manager is not up** (then the helper gives up after a time).

## As built in 6, parts 1 and 2 (the service, the panel and the helper; the login manager is not)

- **Service:** `UnlockWithLogin`, `CreateWithSlot(slot, password)`, `SetLoginSlot`, `RemoveLoginSlot`, `Slots` (read from the header of the file, nothing derived). A password that did not open a vault **that has a `login` slot** is remembered for **ten minutes, in memory, and not while locked** (locking wipes it); the next opening, **by any password**, writes it into the slot. A vault with no `login` slot remembers nothing and never gets one from the login. The prompter is told `login_changed` and the box says so.
- **Panel:** a new keyring asks what it opens with (*the password of my login*, by default, or *only this password*); `l` makes the login password open it too (asking for it) or stops it; the last way in cannot be taken away. A line says which it is.
- **`sysdeck-keyring-login`:** run as the user, the password on its **input** (at most 1024 bytes, text, not a terminal), exactly the bytes that came. It does nothing for a user with no vault file (**the service is not started for them**), waits up to 30 s for the bus of the session, asks, wipes, and says one line. The line has no password. It exits non-zero when the keyring did not open, which the login manager ignores.
- **Tried on the virtual machine** (`nix/tests/keyring.nix`, with the real service, session bus and logind): a keyring with the login way in opens with the helper; a **changed login password** opens nothing and is remembered; opening with the previous one writes it, and then it opens; an empty input is refused; **no password is in the journal**.
- **Not built (part 3):** the privileged side. The worker does not hold the password for the helper yet, `sysdeck-pam` has no `authtok`, `sysdeck-session-exec` has no way to leave its input to the program it starts, and the switch of the administrator does not exist. **Nothing of this runs at login yet.**

## As built in 6, part 3 (the login manager)

- **Off by default.** `/etc/sysdeck/keyring-login` must be a regular file (not a link), owned by root, not writable by group or others; anything else is "off". On NixOS: `programs.sysdeck.login.keyringUnlock = true`. The helper `sysdeck-keyring-login` is installed beside the worker.
- **`sysdeck-session-exec --keep-input USER PROGRAM`:** reads the environment from its input one byte at a time up to an empty entry (a second NUL) and **never reads past it**, then the program it starts inherits that input (without the flag the program gets `/dev/null`). User names that start with `-` are refused.
- **The worker:** `greeter.rs` notes the hidden answers of an attempt; `dialogue.rs` clears them before each attempt and takes the password only when there was exactly one; `keyring.rs` starts `session-exec` with an empty environment and writes environment, terminator and password from a thread of its own (the `Secret` is wiped when dropped) that then waits for the child; `session.rs` does this after the session opens and before the compositor starts. A failure is written to the journal and **never stops the login**.
- **Needs a review by someone other than its author before it runs on a real machine** (the rule of `AGENTS.md` for code that handles passwords). Not yet exercised against real PAM in a VM test.

## As built in 8, part 1 (the readers)

- **`sysdeck-import`** (new crate, no D-Bus, no graphics, no files): `read(bytes, format)` turns the file of another manager into entries of the vault, and `detect` tells the format by the beginning of the file. It reads **Bitwarden (JSON not encrypted, and CSV) and LastPass (CSV, with or without the `totp` column)**. KeePass, 1Password and the encrypted JSON of Bitwarden are the next parts.
- **What it makes:** a login is an entry of kind `password` (user name, address and folder in the attributes, notes kept, the extra fields of Bitwarden added to the notes); its one-time code, if it has one, is an entry of kind `totp` named *"name (code)"*; a secure note is an entry of kind `secret`. **Left out and counted:** cards, identities and the other types (`other_types`), and what the vault would not take, because it is too long or is not a code that can be made (`unusable`). A login stays when only its code fails.
- **Bounds:** the file at most 64 MiB; at most 8192 rows and 64 fields of a row; entries at most 4096 *after* the codes are counted (more is refused with the number, nothing is cut); texts with no control character, as the vault asks. The CSV is read by a reader of our own (`csv.rs`, RFC 4180), so there is no new dependency. An export that is protected with a password is told apart (`Encrypted`) and not read.
- **Memory:** passwords, notes and codes are held in `Zeroizing` memory from the moment they are read. The caller owns the buffer of the file and wipes it.
- **Not done yet:** the preview and the choice of what to do with what is already there (skip, replace, keep both), the dialog of the panel, and the writing of everything in one go through the service.

## As built in 8, part 2 (the service writes a batch)

- **`AddMany`** (`org.sysdeck.Keyring1`): takes **one pipe** that holds a batch (`sysdeck_core::keyring::batch`: a JSON list of items `kind, name, attributes, secret, notes, replaces`), and **adds and replaces all of them in one write, or none**: the vault is cloned, every item is checked as one that came by `Add`, and only a copy that reached the disk replaces the one in memory. It answers how many were added and how many replaced. The caller fills the pipe from a thread of its own (`pipe::stream`), as a batch is bigger than what a pipe holds.
- **Rules:** at most 4096 items and 20 MiB; the kinds are `password`, `secret` and `totp` (a `network` entry is the agent's, never imported); an item with `replaces` takes the place of that entry and **keeps its kind**, and an id that is not there refuses the whole batch; a vault that would pass 4096 entries refuses it too. The journal says who and how many, never what.

## As built in 8, part 3 (the panel)

- **`i`** in the Keyring panel asks for the **path of the file** (`~/` is the home of the user), reads it (at most 64 MiB, never followed by a copy: it lives in wiped memory until it is written or the box is closed) and opens a box that says, **in numbers and never a name or a password**: the format, how many entries, how many one-time codes, **how many are in the keyring already** (the same kind, name, user name and address), how many passwords are **weak** (`sysdeck-strength`), and how many were **left out** (cards, identities, what does not fit). The help line of the first box says what the file is and what deleting it does and does not do.
- **What to do with what is there already** is a choice of the box: **leave the one that is there** (the default), **put the one of the file in its place** (it keeps the id and the kind), or **keep both**. **Enter writes it all or nothing** with `AddMany`, and says how many were added and how many replaced; nothing is written before that, and `Esc` closes the box and forgets the file. A choice that leaves nothing to write says so and keeps the box.
- **User name and address are the attributes `user` and `url`**, as the box of an entry makes them (the importer wrote `username` first, and it was changed so that an imported entry looks like one typed); the folder of the manager is kept in `folder`.
- **Still to do:** KeePass (KDBX and its CSV and XML), 1Password and the encrypted export of Bitwarden, and the export.

## As built in 8, the scaffold for the other formats

Every format is a file of its own in `sysdeck-import` (`keepass_kdbx.rs`, `keepass_csv.rs`, `keepass_xml.rs`, `onepassword.rs`, `bitwarden_encrypted.rs`), each with `looks_like` (how `detect` knows it) and `read`, so that they are built apart and a pull request for one touches almost nothing of the others. A protected file is read with `read_with(bytes, format, &Credentials)` (a password, a key file or both, in wiped memory and never printed); a file that needs them and has none is `Error::NeedsPassword`, and a wrong one `Error::WrongPassword`. In the panel those two open a box that asks for the password and the key file (a path) and read the file again; the first box is the file. The files that are not built yet answer "not a file of a format that is read".

## Stage 7, the Secret Service (decided 2026-12-17, asked for by the user)

The text above says that stage 7 is `org.freedesktop.secrets` with grants per program; this is how it is built and why, **before** it is written, because it is the first thing that gives secrets to programs that are not ours. It is built in **small pull requests, each merged before the next**: this record; the question "may this program?" in the modal window; the identity of a program and the grants; the objects of the service, claiming the name; and a test on the virtual machine with `secret-tool`.

### What it is for, and what it is not

Programs that keep a password through libsecret (`secret-tool`, Chromium and Firefox through it, `git-credential-libsecret`, Evolution, `gh`...) talk to `org.freedesktop.secrets` on the session bus. With ours there, they use the same vault as the panel. **It is not a replacement that takes over by itself:** it is **off by default**, it never takes the name from another keyring, and the bus does not start it (see "The switch").

### What of the specification is built (the minimum that real clients need)

| Part | Decision |
| --- | --- |
| `Service.OpenSession` | **`plain` only.** `dh-ietf1024-sha256-aes128-cbc-pkcs7` is answered with `org.freedesktop.DBus.Error.NotSupported`, which libsecret takes as "ask again with `plain`". Any other algorithm is `NotSupported` too. The reason is in "The exception". |
| `Service.SearchItems`, `GetSecrets`, `Unlock`, `Lock`, `ReadAlias`, property `Collections` | Built. `ReadAlias("default")` is the one collection; any other alias is `/`. |
| `Service.CreateCollection`, `SetAlias` | **Refused** (`NotSupported`): there is one vault and one collection. |
| Collection `/org/freedesktop/secrets/collection/main` (alias `default`) | Built: `Items`, `SearchItems`, `CreateItem` (with `replace`), `Label`, `Locked`, `Created`, `Modified`. `Delete` is refused. |
| Items | Built: `Attributes`, `Label`, `Locked`, `Type`, `Created`, `Modified`, `GetSecret`, `SetSecret`, `Delete`. |
| `Prompt` objects | Built for `Unlock` of a locked keyring: `Prompt(window_id)` asks in the modal window and ends with `Completed(dismissed, result)`; `Dismiss`. The window id is ignored. |
| Signals `ItemCreated`, `ItemChanged`, `ItemDeleted`, `CollectionChanged` | **Not sent** at first: no client of the list above needs them. |

**What is in the collection.** The entries of the vault of kind `password` and `secret`. **Never** `network` (the passwords of NetworkManager are the agent's, stage 5), **never** `totp` (a one-time secret is not what libsecret asks for; it stays in the panel), and **never** the internal entry that holds the grants (below). An entry that a client makes is a `password` with two attributes of the vault: `ss.attrs` (the attributes of the specification as a JSON object, because the vault only takes names in `a-z0-9._-` and the specification has names such as `xdg:schema`; at most 2048 bytes, the limit of a value of the vault, so a client cannot fill the entry) and `ss.type` (the content type, `text/plain` by default). An entry that the panel made shows its own attributes (`user`, `url`...) as the attributes of the item. **A secret that is not text** (not UTF-8, or with control characters other than a new line, or over 64 KiB) is **refused** with `InvalidArgs`; no such client is known, and encoding them is left for when one asks.

**Locked.** A locked vault lists nothing, not even names (they are in the body). So `SearchItems` and `CreateItem` on a locked keyring **ask the user to unlock it** (the prompter of stage 4, as `UnlockWithPrompt`) and go on if it opens, and `Unlock` of the specification returns a prompt object for the clients that do it by the book. If the user closes the question, `SearchItems` answers an empty result and the rest answers `org.freedesktop.Secret.Error.IsLocked`. A client with the usual 25 seconds of D-Bus may give up before the user types; it asks again, which is fine.

### The exception: secret bytes in a message

The rule of this keyring is that **secrets never travel in a message** (pipes). **The Secret Service puts them in one**: `Item.GetSecret` answers `(session, parameters, value, content_type)` with the bytes of the secret, and `CreateItem` and `SetSecret` receive them. The specification has no pipe, and the clients cannot be changed. The exception is **this and nothing else**:

- The transport is **the session bus of the user**, which only that user (and root) can connect to. The daemon of the bus and a monitor of the same user can read the message; that is not a new boundary: a program of the same user that can attach a monitor can read the memory of the clients too.
- That is why **`plain` alone is accepted**: the `dh` session would only hide the secret from the daemon of the user's own bus, at the price of a 1024-bit group and AES-CBC (weaker than the vault itself) and of a big-number implementation that we would have to add and review. It can be added **later**, with a modern group, if it is asked for; it is not needed to work.
- **Our copies are wiped:** what comes in is read into `Zeroizing` memory and moved, never cloned; what goes out is built from the entry's `Zeroizing` secret, and the message is the only other copy. The journal never has a secret, a label or an attribute value: only the name of the program and counts.
- `org.sysdeck.Keyring1` keeps using pipes. The exception is only in `org.freedesktop.Secret.*`, which is served only while **the switch is on**.

### Grants: which program may

A program that talks to the Secret Service is **found out by the bus, never by what it says of itself**: the service asks the daemon for the process of the connection (`GetConnectionUnixProcessID`), reads **`/proc/<pid>/exe`** and hashes the file that is running (SHA-256, at most 256 MiB; a file that cannot be read or is larger is a program that cannot be told, and is **denied**). A program is **its executable path and that hash**, so a binary that is replaced (an update, or someone's change) is **a new program that asks again**. **Not covered:** an interpreter (`python3`, `node`, `bash`) is one program for every script it runs, since what runs is not the executable; the question shows the path, and whoever grants a `python3` knows what it is. And a process that exits while another holds its socket leaves a pid that can be reused before it is read; reading the process through a file descriptor of it (`ProcessFD` of newer buses) is left as a hardening.

**The first time a program reads or writes** (`SearchItems`, `GetSecret`, `GetSecrets`, `CreateItem`, `SetSecret`, `Delete`; opening a session and `ReadAlias` give nothing and need no grant) the modal asks: **this time**, **always** or **never**.

- *This time* is kept **in memory by the connection of the program** (its unique name, which the bus never reuses) until the vault locks.
- *Always* and *never* are kept **in the vault**, as one internal entry (kind `secret`, attribute `sysdeck.internal` = `grants`, a JSON list of path, hash and verdict; at most 64 programs, with paths of at most 512 bytes, so that the list fits the 64 KiB of a secret). **Why in the vault and not in a file of its own:** a file that the service reads and a program of the same user can write is a file that the program edits to grant itself the right; the vault can only be written by the service that holds the key. The cost is that grants cannot be consulted while locked, and nothing is read or written while locked anyway (the first question is the unlock, the second is the grant). The entry is hidden from `List`, so the panel does not show it; showing and **revoking** grants in the panel is a later small pull request. *Never* answers `org.freedesktop.DBus.Error.AccessDenied` with no window.
- If the question **cannot be asked** (no prompter) or the user closes it, the answer is `AccessDenied` for that call and nothing is kept.
- **The panel and the prompt of sysdeck are not asked**: they use `org.sysdeck.Keyring1`, not this.

**What the grants do not protect** (written so that nobody believes more): a program of the same user that calls `org.sysdeck.Keyring1` directly (`GetSecret` of an id taken from `List`) **does not go through them**. "Who may ask" of `org.sysdeck.Keyring1` is the item left open since 3a, and it is **the next thing to do after stage 7**, for the same reasons. Until then, turning the Secret Service on does not make the keyring weaker than it already is, and does not make it stronger against hostile programs of the user either.

### The switch

**Off by default.** The service serves `org.freedesktop.secrets` **only if `SYSDECK_KEYRING_SECRET_SERVICE=1`** is in its environment (a drop-in of the user unit: `systemctl --user edit sysdeck-keyringd`, `[Service] Environment=SYSDECK_KEYRING_SECRET_SERVICE=1`). **There is no activation file for the name** in `packaging/user/`, so nothing starts the keyring because a program asked for secrets. **If another program owns the name** (gnome-keyring, KWallet, KeePassXC) the request is made **without** replacing or queueing, and when it fails the service says so in one line to the journal and goes on without it: **it never takes the place of another keyring**.

### How it is built

1. **This record.**
2. **The question in the modal:** a kind `allow` of the prompter protocol (`Ask("allow", {program, action})`, the answer `once`, `always` or `never` in the pipe) and its box in `sysdeck-keyring-prompt`. A prompter that does not know it fails, and that is *no*.
3. **Programs and grants:** `peer` (the process of a connection, its executable and its hash), `grants` (the list, in the vault) and the check that asks.
4. **The objects** (`secret_service`): session, service, collection, items and prompts; the switch; the name taken without replacement. Tests against a private bus with a client that speaks the specification.
5. **The virtual machine:** `nix/tests/keyring-secrets.nix` with `secret-tool` (libsecret): store, look up, clear, a program asked once, "never", the name taken by another program, and no secret in the journal.

**Tests:** unit (identity, grants, conversion of attributes), integration (a private bus and a client as the specification says), mutation on every crate that changes, and types (grants and identity are types of their own, not strings).

**Needs a review by someone other than its author before it runs on a real machine** (the rule of `AGENTS.md` for what handles secrets).

## As built in 8, encrypted Bitwarden

`bitwarden_encrypted.rs` reads "Account/Vault export, password protected". It was written from what the open source clients of Bitwarden do (their export and key services, as remembered, not checked against a file made by a real account: the round trips of the tests use our own encrypt side, with the same rules), so a file from a real account is the first thing to try on the machine.

- **The key:** `kdfType` 0 is PBKDF2-SHA256 over the password and the bytes of `salt` as the text it is (the file's `salt` is already a base64 text; it is not decoded). Type 1 is Argon2id with `kdfIterations` passes, `kdfMemory` MiB and `kdfParallelism` lanes, and the salt of Argon2 is the SHA-256 of the same text (the clients do this because Argon2 wants a longer salt). The 32 bytes are the master key, which is stretched with HKDF-Expand-SHA256 (one block, info `enc` and `mac`) into the key that encrypts and the key that authenticates. No lowercasing or trimming, as for the login.
- **The strings:** type 2, `2.<iv>|<ciphertext>|<mac>` in base64, with an iv of 16 bytes, a mac of 32 and a ciphertext of whole blocks. The HMAC-SHA256 of the iv and the ciphertext is checked, in constant time (`verify_slice`), before anything is decrypted; then AES-256-CBC and PKCS7. Another type is an error.
- **The password:** `encKeyValidation_DO_NOT_EDIT` is opened first; if its mac does not fit, it is `Error::WrongPassword` (a changed file and a wrong password cannot be told apart, and are not). A `data` that does not open after that is `Error::Malformed`. No password is `Error::NeedsPassword`, answered before the KDF runs.
- **Bounds before the KDF runs:** PBKDF2 at most 5,000,000 passes; Argon2id at most 256 MiB, 10 passes and 4 lanes; every one at least 1; a salt of 1 to 256 bytes; the strings checked piece by piece (all of them before the KDF, so a cut file costs nothing). More is `Error::Malformed`.
- **After:** the plaintext is held in wiped memory, must be text, and is read by the same reader as the unprotected export (so a plaintext that is not an export, or says it is encrypted itself, is an error). Keys are wiped too. Nothing prints the password or what was decrypted.
- **Dependencies:** `aes`, `cbc`, `hmac`, `sha2` and `pbkdf2` (RustCrypto, the older line that `pbkdf2` stands on) and `argon2` (as the vault), all MIT or Apache-2.0; HKDF-Expand is three lines over `hmac` and has a test with the vector of RFC 5869.

## As built in 8, 1Password

- **`onepassword.rs`** reads the **`.1pux`**: a zip whose member `export.data` is a JSON of accounts, vaults and items. It uses the `zip` crate (MIT) with `default-features = false` and only the deflate reader (no encryption, no other codec; the `zopfli` of the default features only compresses and is not pulled in). **Only `export.data` is opened**, in memory: nothing is extracted, no path of the zip is ever used, and the icons and attachments are never read.
- **Bounds:** a file is taken for a `.1pux` (`detect`) when it begins with `PK\x03\x04` and the list of members has `export.data`, with nothing read of any member. At most **64 members**; `export.data` at most **64 MiB uncompressed**, checked from the size it declares *and* while reading (the buffer is made for the declared size, the read is held to it, and one more byte is an error), so a header that lies cannot grow the memory. A zip that is cut, broken, encrypted or in a form the crate refuses is `Malformed`; a zip with no `export.data` is `NotRecognised`. The JSON is read into wiped memory (the text of a field is read straight into `Zeroizing`), and the entries are at most 4096 as in every format.
- **What it makes:** category `001` (login) gives a `password` entry (field with `designation` `username` and `password`; address from `overview.url` or the first of `overview.urls`; `notesPlain` as notes; the name of the vault in `folder`); `003` (secure note) gives a `secret` entry. The first one-time code found in a field of a section (`value.totp`) is an entry `totp` named *"name (code)"*. **Left out and counted in `other_types`:** every other category (cards, identities, passwords, documents...) and the items that are archived or in the trash.
