# Printing

Decision record for the Printing panel (`sysdeck-printing`). **Status: proposed 2026-12-18, nothing built; the exceptions below are not in force until the user accepts them** (step 0, no code). The rules in `AGENTS.md` still apply.

## Facts this rests on

- **CUPS has no D-Bus API for management.** It speaks IPP over HTTP, on the unix socket `/run/cups/cups.sock` (and optionally TCP 631). Its only D-Bus piece is the notifier (`org.cups.cupsd.Notifier`), which cupsd *emits* to subscribers as signals.
- **cupsd authorizes by the peer's credentials on that socket** (`cupsd.conf` policies). Any local user may list printers and jobs and cancel **their own** jobs; the admin operations (add/modify/delete printers, pause/resume, set default, cancel jobs of others) need a member of `SystemGroup` (`lpadmin` on Debian, `wheel`/`sys` on Fedora, `wheel` on NixOS) or root. A member of that group is close to root (an admin can point `ErrorLog`, `FileDevice` or a `file:` device at a path), so **no sysdeck process is put in that group**.
- **`cups-pk-helper`** is a system D-Bus service (`org.opensuse.CupsPkHelper.Mechanism`, root, activated on demand) that does the admin operations for unprivileged callers after asking polkit (`org.opensuse.cupspkhelper.mechanism.*`: `printer-add`, `printer-edit`, `printer-remove`, `class-edit`, `job-edit`, `job-not-owned-edit`, `server-settings`; policy file `org.opensuse.cupspkhelper.mechanism.policy`). Its methods cover: add a printer with a device URI and PPD (`PrinterAdd`, `PrinterAddWithPpdFile`), delete, set device URI, set default, enable/disable (`PrinterSetEnabled`), accept/reject jobs, share, set options, class membership, and job cancel/restart/hold-until. It is packaged by Fedora, Debian and Arch and is a dependency of GNOME's printer settings. **To verify on each target before building** (the method list and action ids above are from memory and from the packaging pages, not yet from `busctl introspect`): whether it is installed by default on NixOS (the `services.printing` module does not add it as far as known, so our module would), and whether `PrinterAdd` accepts the driverless model (`everywhere`) or only a PPD file. If it only takes a PPD, a driverless add cannot be done through it.
- **Rust IPP crates:** `ipp` (Apache-2.0, GPL-3 compatible) implements RFC 8010/8011 with an async client over `reqwest` (HTTP/TLS, `http(s)://` only, no unix socket) and a large dependency tree; it is built to talk to printers, not to cupsd's socket. Other crates are older or unmaintained (license and state to be re-checked when step 2 starts, as `AGENTS.md` requires). We would use only its codec, so the cost is not worth it: **RFC 8010 is small** (an 8-byte header, attribute groups, about ten value tags), and our own parser fits the rule that everything from outside is bounded before it is allocated.
- **Discovery:** network printers announce on DNS-SD (`_ipp._tcp`, `_ipps._tcp`) through avahi, which has a D-Bus API (`org.freedesktop.Avahi`, system bus). USB printers are already seen by the USB panel (class 0x07); the printing panel only links to it and never opens the device.

## Decision

**Reads and the user's own jobs through our own IPP client over the cupsd socket, in the unprivileged TUI; every admin write through `cups-pk-helper` over the system bus.** No new privileged code of ours, no new capability, no group membership.

1. **Reads and own jobs: IPP on `/run/cups/cups.sock` (exception to "everything through D-Bus").** Justification: cupsd offers no D-Bus management API, so there is nothing on the bus to use; the socket is local, authenticated by peer credentials (cupsd, not us, decides), and the client is unprivileged and gains nothing it did not already have from `lpstat`. The exception covers **only**: `CUPS-Get-Printers`, `CUPS-Get-Classes`, `Get-Printer-Attributes`, `Get-Jobs`, `Get-Job-Attributes`, `Print-Job` (test page), and `Cancel-Job`/`Hold-Job`/`Release-Job` on jobs the caller owns. It never sends a request that needs `SystemGroup`; if cupsd answers `forbidden` the panel says the action needs authorization instead of retrying. The client is a small crate (`sysdeck-ipp`, no D-Bus, no graphics, `forbid(unsafe_code)`), blocking, run in a panel `Job`. No binding to libcups (C, `unsafe`, reads config files, spawns helpers).
2. **Admin writes: `cups-pk-helper` (no exception, it is D-Bus).** Printer add/remove, enable/disable, accept/reject, set default, set options, jobs of other users. polkit asks through the TUI's polkit agent (`docs/design/authorization.md`). The panel adds no polkit action of its own.
3. **Events: `org.cups.cupsd.Notifier` not used in the first build.** It needs a `Create-Printer-Subscription` with a `dbus://` recipient and renewals, and delivery is best effort. The panel polls with `Outbox::rest` (only while shown, see `panels.md`): jobs every 3 s, printers every 10 s, and re-reads after any action. Revisit if polling shows as a cost.
4. **Discovery: avahi over D-Bus, read-only,** only to propose URIs in the add dialog. TXT records (`rp`, `ty`, `UUID`) are untrusted text. Nothing is added unless the user chooses it. Without avahi, the user types a URI.
5. **No service of ours (`sysdeck-printd`) by default.** Fallback if `cups-pk-helper` is missing on a supported target or cannot add a driverless printer: the panel says "install cups-pk-helper" and hands off to the Terminal with the `lpadmin` command shown, as with pacman (`docs/design/packages.md`). A service of ours would have to be a cupsd admin (root-equivalent through cupsd) behind a fixed list of operations and its own polkit actions; that is a decision of its own and **is not made here**.

## Core scope (the user's four items, 2026-12-18)

| # | What | Route | polkit action |
| --- | --- | --- | --- |
| 1 | **Automatic discovery.** USB: printers connected (udev `usb` class 0x07 and the `usblp` `ieee1284_id` attribute in sysfs when present, vendor/product/serial from udev properties; the USB panel shows the device and links here). Network: avahi `_ipp._tcp`, `_ipps._tcp`, and `_printer._tcp` (LPD, listed but offered only as "not supported", see Scope). Already configured queues come from IPP. Driverless (IPP Everywhere) is the first choice offered for anything with `_ipp(s)._tcp` and `rp`/`ty`/`URF`/`pdl` in its TXT record. | udev (read-only, the `udev` crate the USB panel already uses; no device is opened), avahi on the system bus (read-only), IPP `CUPS-Get-Printers` | none (reads). `CUPS-Get-Devices` is **not** used: cupsd runs backends as root for it and requires an admin; the device ID of a USB printer without `usblp` is not read by opening the device, it is shown as unknown and the user may choose by hand. |
| 2 | **Add by hand.** Choose a discovered device or type a URI (`ipp`, `ipps`; `usb:` and `socket:`/`lpd:` only if the user accepts it in question 5, see Scope), then the **driver**: *driverless* (`everywhere`), or a PPD matched by the IEEE 1284 device ID (cupsd matches it itself in `CUPS-Get-PPDs` with `ppd-device-id`), or chosen by hand from the **installed** PPDs listed with IPP `CUPS-Get-PPDs` (`ppd-name`, `ppd-make-and-model`, `ppd-natural-language`, bounded: 5,000 entries, 256 B per name; the query may be narrowed by `ppd-make`, so the whole database is never pulled). The list is what is installed: if the matching driver package is missing (`cups-filters`, `foomatic`, `hplip`, `gutenprint`, a vendor package) the panel says that no installed driver matches this device, names the packages to look for, and offers the Packages panel; it installs nothing itself. | list: IPP `CUPS-Get-PPDs` (open to any user in the default policy; if a site restricts it, "forbidden" is shown and only driverless is offered). Add: D-Bus `cups-pk-helper` `PrinterAdd(name, uri, ppd, info, location)` (`PrinterAddWithPpdFile` is **not** used: no file of ours is handed to root) | `org.opensuse.cupspkhelper.mechanism.printer-add` (auth_admin by default) |
| 3 | **Print a test page.** The built-in fixed document, to the chosen queue. | IPP `Print-Job` (own job, no admin) | none; cupsd's own policy decides |
| 4 | **Set the default printer.** | D-Bus `cups-pk-helper` `PrinterSetDefault` | `...mechanism.printer-edit` (a system default; the user's `lpoptions` is not written) |

Also built, from the first plan: state of printers and classes, enable/disable, accept/reject, the queue with cancel/hold/release, remove a printer (`...printer-remove`), options. All with the pinning and the limits below.

## Scope

Built, read-only first:

- Printers and classes: name, state (`idle`, `processing`, `stopped`), `printer-state-reasons`, accepting jobs, device URI (any `user:password@` removed before it is shown or logged), shared, default.
- Default printer: set (admin, `printer-edit`). The user's own default (`~/.cups/lpoptions`) is not written.
- Enable/disable and accept/reject jobs. "Pause/resume" in the UI means enable/disable.
- Queue: jobs per printer with owner, name, size, state, pages, time; filter "mine" or "all". Cancel, hold and release own jobs by IPP; jobs of other users through `job-not-owned-edit`. No "cancel all".
- Test page: `Print-Job` of a **fixed document built into the binary** (a few KB), never a file chosen by the user.
- Add a printer (see the core table: driverless, matched PPD or an installed PPD chosen by hand) and remove one. `file:`, `smb:`, `cups-brf:` and any backend that runs a program are refused always. `socket:` and `lpd:` are refused in the first build and decided in question 5; `usb:` URIs are built only from a udev entry the panel itself showed, not typed.
- Options by IPP attributes: `media`, `sides` (duplex), `print-quality`, `print-color-mode`. A value is accepted only if the freshly read `*-supported` lists it; written as the printer's default (`printer-edit`).

**Not built:** installing drivers, uploading or editing a `.ppd`, `PrinterAddWithPpdFile`; printing user files (the application's job); `lp`, `lpstat`, `lpadmin` or any shell spawned; server settings (`cupsd.conf`, remote admin, `server-settings`); SMB; print accounting, quotas and policies; scanners (SANE); `Create-Local-Printer`; cups-browsed configuration; Bluetooth printers; IPP over TCP to cupsd or straight to a printer (everything goes through cupsd).

## Security rules

- **Untrusted input.** Every string in an IPP response is chosen by users, printers or mDNS. Bounds, checked before allocating: whole response 1 MiB, 256 attribute groups, 512 attributes per group, 64 values per attribute, 1 KiB per text value (255 for `name` types), 4 KiB per URI, 500 printers, 2,000 jobs, collection nesting at most 4. A declared length larger than the remaining bytes, a bad tag, a truncated group or a bad status is an `Err`, never a panic or an allocation of the declared size. Requests have a deadline; `Get-Jobs` uses `limit` and `first-job-id` so a huge queue is paged.
- **Control characters.** Every string from IPP or DNS-SD (printer name, info, location, job name, user, URI, reasons) goes through one function before it is drawn or logged: C0/C1 controls, ESC and DEL are replaced, bidi and zero-width format characters removed, length cut by display width. A job named `\x1b]52;...` is shown as text. Same rule as the Terminal panel's escape sequences.
- **No shells.** No `lp`, `lpstat`, `lpadmin`, `lpoptions` or `cupsenable` is spawned and no argument is built into a command line. The Terminal handoff shows the command and the user presses Enter.
- **Names are keys, not trust.** A printer name is accepted only as `[A-Za-z0-9_.-]{1,127}` before it goes into a URI or a D-Bus call; a job id is a positive `i32`.
- **Anti-TOCTOU.** Every admin action (default, enable/disable, remove, options, cancel of another user's job, add) pins its target when confirmed: printer name plus `printer-uuid` (and `printer-state-change-time`), or job id plus `job-uuid` and owner. Right before acting the panel re-reads them over IPP and aborts, saying why, if the printer was removed and re-created under the same name (UUID differs), the job finished or its id was reused (UUID or owner differs), or the state the user confirmed on changed. The confirmation for remove names the printer and the number of queued jobs read at that moment.
- **Credentials.** A device URI with `user:pass@` is never shown, logged or journaled; the add dialog refuses one and says so.
- **cupsd not installed or not running.** Socket missing or refused (`ENOENT`, `ECONNREFUSED`) or silent past the deadline: one translated message, "CUPS is not running" (when `cups.socket` is enabled, the first connect starts it, so this means it failed) or "CUPS is not installed" (no `cups.socket` or `cups.service` known to systemd), and no table. The panel does not start units; the Services panel does. A `forbidden` answer, or `cups-pk-helper` absent from the bus, marks that action only ("needs authorization", "install cups-pk-helper"); reads keep working.
- **Least privilege.** Nothing new runs as root or holds a capability. cupsd and `cups-pk-helper` are the distribution's; polkit and the journal already record admin actions, so the panel keeps no log of its own.

## Layout

- `crates/sysdeck-ipp`: IPP/1.1 encoder and bounded decoder, a blocking client over `UnixStream`, typed operations for the list above, `sanitize` for text. No D-Bus, no graphics, no `unsafe`. Files under 300 lines (`wire`, `limits`, `operations`, `client`).
- `crates/sysdeck-printing`: the panel (`pub fn panel()`), its own `locales/` (en-US and es-ES, same keys), a `PrintBackend` trait (`list_printers`, `list_jobs`, `set_enabled`, ...) with the IPP plus cups-pk-helper implementation and a fake for tests, so the panel depends on neither. The cups-pk-helper calls are a `zbus` proxy in this crate.
- `sysdeck-core`: nothing, unless a service is later chosen.
- Shell: optional dependency and feature `printing`, one line in `registry.rs`, an entry in the panel's `shortcuts`, an icon if needed (`icon-font.md`).

## Build steps

1. This record accepted by the user, plus the checks of `cups-pk-helper` on NixOS, Fedora and Debian (`busctl introspect`, driverless add).
2. `sysdeck-ipp`: wire format and limits, with unit and table tests (truncated, oversized, nested, bad tags). License check of any dependency.
3. `sysdeck-ipp` client and read operations against a fake server on a unix socket.
4. `sysdeck-printing`, read-only: printers, classes, queue, states, the "not running" screen, sanitizing.
5. Own-job actions (cancel, hold, release) and the test page.
6. Admin actions through `cups-pk-helper`, with pinning and re-read.
7. Discovery (udev, avahi), add driverless and by PPD (`CUPS-Get-PPDs` list, device-ID match), remove.
8. Options (media, sides, quality).
9. NixOS module line (`services.printing` plus `cups-pk-helper`) and packaging notes, reviewed before use.

## Tests

- **Unit:** each decoder bound has a test at the limit and one over it; `sanitize` (ESC, OSC 52, bidi, wide characters); name and URI validation (refused schemes, credentials, paths); pinning logic; state mapping.
- **Integration:** a fake IPP server on a unix socket in a private temp dir (removed on drop and when killed) answering canned frames, including hostile ones (declared length 4 GiB, endless attribute stream, slow reply); a fake `org.opensuse.CupsPkHelper.Mechanism` on a private bus (`sysdeck-testutil`) that records calls, proving a changed UUID aborts before any call and that a polkit denial is shown; panel tests through `PrintBackend` fakes (running, not running, forbidden, helper missing).
- **Mutation:** `cargo mutants --test-workspace false -p sysdeck-ipp -p sysdeck-printing` (TMPDIR on disk); survivors in limits and pinning are failures.
- **Types:** `forbid(unsafe_code)`; newtypes `PrinterName`, `JobId`, `SafeText`, `PrinterUri` so an unchecked string cannot reach a D-Bus call; en-US/es-ES keys test.
- **Not testable here:** a real cupsd and a real printer; checked by hand on hardware before release.

## Open questions for the user

1. May the TUI speak IPP on `/run/cups/cups.sock` for reads and own jobs (the exception to "everything through D-Bus", justified above)?
2. Is `cups-pk-helper` accepted as the way to administer (a dependency to install, on NixOS added by our module), or do you prefer a service of ours despite it needing a cupsd admin identity?
3. If `cups-pk-helper` cannot add a driverless printer (`PrinterAdd` with the `everywhere` model), or cannot take a PPD by name: accept "unsupported, use the Terminal handoff", or build the service?
4. Polling now (3 s and 10 s while shown), notifier later: agreed?
5. Are `socket://` (JetDirect) and `lpd://` URIs allowed when typed by hand, with a visible warning? They are plain, unauthenticated TCP to an address the user types. (Default proposed: no.)
6. Test page: a document built into the binary, or the PDF CUPS ships (`testprint`, path varies by distribution)?
